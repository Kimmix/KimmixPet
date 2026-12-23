use super::beat::{BeatTracker, Pulse};
use std::ptr::null_mut;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Media::MediaPlaybackType;
use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, S_OK};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_NOPERSIST, IAudioCaptureClient, IAudioClient,
    IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEXTENSIBLE, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{GUID, Result};

struct MediaWorker {
    requests: SyncSender<()>,
    results: Receiver<bool>,
}

impl MediaWorker {
    fn start() -> Option<Self> {
        let (requests, work) = mpsc::sync_channel(1);
        let (completed, results) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("media sessions".into())
            .spawn(move || {
                // Keep WinRT activation and remote session calls off the window thread.
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    return;
                }
                let mut manager = None;
                while work.recv().is_ok() {
                    let playing = match check_playing(&mut manager) {
                        Ok(playing) => playing,
                        Err(_) => {
                            manager = None;
                            false
                        }
                    };
                    if completed.send(playing).is_err() {
                        break;
                    }
                }
                drop(manager);
                unsafe { RoUninitialize() };
            })
            .ok()?;
        Some(Self { requests, results })
    }
}

fn check_playing(manager: &mut Option<SessionManager>) -> Result<bool> {
    if manager.is_none() {
        *manager = Some(SessionManager::RequestAsync()?.join()?);
    }
    let sessions = manager.as_ref().unwrap().GetSessions()?;
    any_playing((0..sessions.Size()?).map(|index| plays_music(&sessions.GetAt(index)?)))
}

fn plays_music(session: &Session) -> Result<bool> {
    let info = session.GetPlaybackInfo()?;
    if info.PlaybackStatus()? != PlaybackStatus::Playing {
        return Ok(false);
    }
    match info.PlaybackType() {
        Ok(kind) => Ok(kind.Value()? == MediaPlaybackType::Music),
        // The projection maps a successful null IReference to an empty error.
        Err(error) if error.code() == S_OK => Ok(true),
        Err(error) => Err(error),
    }
}

/// One failing player must not hide another. Report its error only when nothing plays,
/// so the caller still reconnects.
fn any_playing(sessions: impl Iterator<Item = Result<bool>>) -> Result<bool> {
    let mut result = Ok(false);
    for session in sessions {
        match session {
            Ok(true) => return Ok(true),
            Ok(false) => {}
            Err(error) => result = Err(error),
        }
    }
    result
}

#[test]
fn failing_player_does_not_hide_another() {
    let failed = || Err(E_FAIL.into());
    assert!(any_playing([failed(), Ok(false), Ok(true)].into_iter()).unwrap());
    assert!(any_playing([failed(), Ok(false)].into_iter()).is_err());
    assert!(!any_playing([Ok(false)].into_iter()).unwrap());
}

#[derive(Default)]
pub(super) struct MediaPoll {
    worker: Option<MediaWorker>,
    next_poll: i64,
    pending: bool,
    playing: bool,
}

impl MediaPoll {
    pub(super) fn update(&mut self, now: i64, enabled: bool) {
        if !enabled {
            *self = Self::default();
            return;
        }
        if let Some(worker) = &self.worker {
            match worker.results.try_recv() {
                Ok(playing) => {
                    self.playing = playing;
                    self.pending = false;
                }
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.playing = false;
                    self.pending = false;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.pending || now < self.next_poll {
            return;
        }
        self.next_poll = now + 1000;
        if self.worker.is_none() {
            self.worker = MediaWorker::start();
        }
        self.pending = self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.requests.try_send(()).is_ok());
    }

    pub(super) fn playing(&self) -> bool {
        self.playing
    }
}

const ENDPOINT_RETRY_MS: i64 = 3000;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xfffe;
const FLOAT_SUBFORMAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

struct Capture {
    capture: IAudioCaptureClient,
    engine: IAudioClient,
    tracker: BeatTracker,
    channels: usize,
    qpc_frequency: i64,
}

impl Capture {
    fn start(device: &IMMDevice) -> Result<Self> {
        // Core Audio owns both the mix format and every packet buffer.
        unsafe {
            let engine: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = engine.GetMixFormat()?;
            if format.is_null() {
                return Err(E_FAIL.into());
            }
            let header = format.read_unaligned();
            let channels = usize::from(header.nChannels);
            let rate = header.nSamplesPerSec;
            let is_float = header.wFormatTag == WAVE_FORMAT_IEEE_FLOAT
                || (header.wFormatTag == WAVE_FORMAT_EXTENSIBLE && header.cbSize >= 22 && {
                    let extended = format.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned();
                    let subformat = extended.SubFormat;
                    subformat == FLOAT_SUBFORMAT
                });
            let initialized = if is_float
                && header.wBitsPerSample == 32
                && usize::from(header.nBlockAlign) == channels * size_of::<f32>()
                && channels > 0
                && rate >= 100
            {
                engine.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_NOPERSIST,
                    2_000_000,
                    0,
                    format,
                    None,
                )
            } else {
                Err(E_NOTIMPL.into())
            };
            CoTaskMemFree(Some(format.cast()));
            initialized?;
            let capture = engine.GetService()?;
            let mut qpc_frequency = 0;
            QueryPerformanceFrequency(&mut qpc_frequency)?;
            engine.Start()?;
            Ok(Self {
                capture,
                engine,
                tracker: BeatTracker::new(rate),
                channels,
                qpc_frequency,
            })
        }
    }

    fn read(&mut self, now: i64) -> Result<()> {
        // A limited number of packets keeps a busy endpoint from blocking the UI.
        unsafe {
            let mut qpc = 0;
            QueryPerformanceCounter(&mut qpc)?;
            let qpc_ms = qpc as f64 * 1000.0 / self.qpc_frequency as f64;
            for _ in 0..64 {
                if self.capture.GetNextPacketSize()? == 0 {
                    break;
                }
                let mut data = null_mut();
                let mut frames = 0;
                let mut flags = 0;
                let mut start_qpc = 0;
                self.capture.GetBuffer(
                    &mut data,
                    &mut frames,
                    &mut flags,
                    None,
                    Some(&mut start_qpc),
                )?;
                if frames == 0 {
                    break;
                }
                let frame_count = frames as usize;
                let end = if flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0
                    && start_qpc != 0
                {
                    now as f64 + start_qpc as f64 / 10_000.0 - qpc_ms
                        + self.tracker.duration(frame_count)
                } else {
                    now as f64
                };
                if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    self.tracker.push(frame_count, end, |_| 0.0);
                } else {
                    let samples = data.cast::<f32>();
                    self.tracker.push(frame_count, end, |frame| {
                        let left = samples.add(frame * self.channels);
                        let sample = left.read_unaligned();
                        f64::from(if self.channels == 1 {
                            sample
                        } else {
                            (sample + left.add(1).read_unaligned()) * 0.5
                        })
                    });
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // The UI apartment owns the client and releases its service before the engine.
        let _ = unsafe { self.engine.Stop() };
    }
}

#[derive(Default)]
pub(super) struct OutputReading {
    pub(super) pulse: Option<Pulse>,
    pub(super) peak: f32,
    pub(super) reset_phase: bool,
}

#[derive(Default)]
pub(super) struct Output {
    enumerator: Option<IMMDeviceEnumerator>,
    endpoint: Option<(String, IMMDevice)>,
    capture: Option<Capture>,
    meter: Option<IAudioMeterInformation>,
    next_endpoint: i64,
    next_capture: i64,
    next_meter: i64,
}

impl Output {
    fn endpoint(&mut self) -> Result<(String, IMMDevice)> {
        unsafe {
            if self.enumerator.is_none() {
                self.enumerator = Some(CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?);
            }
            let device = self
                .enumerator
                .as_ref()
                .unwrap()
                .GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let id = device.GetId()?;
            let name = id.to_string().map_err(|_| E_FAIL);
            CoTaskMemFree(Some(id.0.cast()));
            Ok((name?, device))
        }
    }

    pub(super) fn update(&mut self, now: i64, sync: bool, show_meter: bool) -> OutputReading {
        let mut result = OutputReading::default();
        if !sync && !show_meter {
            *self = Self::default();
            return result;
        }
        if now >= self.next_endpoint {
            self.next_endpoint = now + ENDPOINT_RETRY_MS;
            let endpoint = self.endpoint().ok();
            if self.endpoint.as_ref().map(|(id, _)| id) != endpoint.as_ref().map(|(id, _)| id) {
                self.capture = None;
                self.meter = None;
                self.next_capture = now;
                self.next_meter = now;
                result.reset_phase = true;
            }
            self.endpoint = endpoint;
        }
        if !sync {
            self.capture = None;
            self.next_capture = now;
        }
        if !show_meter {
            self.meter = None;
            self.next_meter = now;
        }
        let Some((_, device)) = &self.endpoint else {
            return result;
        };
        if sync && self.capture.is_none() && now >= self.next_capture {
            self.next_capture = now + ENDPOINT_RETRY_MS;
            self.capture = Capture::start(device).ok();
        }
        if let Some(capture) = self.capture.as_mut() {
            if capture.read(now).is_ok() {
                result.pulse = capture.tracker.pulse;
            } else {
                self.capture = None;
                self.next_capture = now + ENDPOINT_RETRY_MS;
                result.reset_phase = true;
            }
        }
        if show_meter && self.meter.is_none() && now >= self.next_meter {
            self.next_meter = now + ENDPOINT_RETRY_MS;
            self.meter = unsafe { device.Activate(CLSCTX_ALL, None) }.ok();
        }
        if let Some(meter) = &self.meter {
            match unsafe { meter.GetPeakValue() } {
                Ok(peak) => result.peak = peak,
                Err(_) => {
                    self.meter = None;
                    self.next_meter = now + ENDPOINT_RETRY_MS;
                }
            }
        }
        result
    }
}

// Deliberately separate from --test. This check opens the default render
// endpoint, reads no microphone input, and never saves audio or session data.
pub(crate) fn check_endpoint() -> std::result::Result<(), String> {
    let mut output = Output::default();
    let (_, device) = output
        .endpoint()
        .map_err(|e| format!("Default endpoint {e}"))?;
    let meter: IAudioMeterInformation =
        unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(|e| format!("Peak meter {e}"))?;
    let mut capture = Capture::start(&device).map_err(|e| format!("Loopback {e}"))?;
    for i in 1..=8 {
        std::thread::sleep(std::time::Duration::from_millis(25));
        unsafe { meter.GetPeakValue() }.map_err(|e| format!("Peak {e}"))?;
        capture
            .read(i * 25)
            .map_err(|e| format!("Loopback packet {e}"))?;
    }
    std::thread::spawn(|| {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
        let result = check_playing(&mut None)
            .map(|_| ())
            .map_err(|e| format!("Media session {e}"));
        unsafe { RoUninitialize() };
        result
    })
    .join()
    .map_err(|_| "Media session thread failed".to_owned())?
}
