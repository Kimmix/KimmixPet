# Kimmix Desktop Pet feature checklist

Checked rows have automated coverage for the core behavior. Unchecked rows still rely on manual verification. See the [benchmark notes](benchmarks/README.md) for measurement limits.

## Window, preferences and controls

- [x] Embed the existing sprite sheet, frame metadata and icon. Display the transparent 80 × 68 sprite with nearest-neighbor scaling in a borderless window without a taskbar button or activation on initial show.
- [ ] Provide the pet and notification-area menus, check marks and, with Shift held, animation previews. Support releasing a held pose, Always on top, Bring home, Restart Kimmix and Quit Kimmix. Tray left-click brings the pet home on the pointer’s monitor.
- [x] Support 1×, 1.25×, 1.5×, 1.75× and whole steps from 2× through 6×, with a 3× default, multiplied by the display scaling of the current monitor. Preserve the horizontal center and bottom when resizing on the desktop, and the seat anchor when resizing on a ledge. Clamp placement to the monitor work area, and return to a visible monitor when the current one disappears.
- [x] Preserve preferences and desktop position across launches, including when quitting or restarting from a perch. Read existing settings from `%LOCALAPPDATA%\KimmixPet-Rust\settings.json`. Handle absent settings with defaults, replace only invalid values and keep a copy of an unreadable file. Manual poses and attached windows are session state. Restart releases the single-instance guard and relaunches in Automatic mode. Register with Windows startup only on request, and remove the entry when turned off.

## Playback and interaction

- [x] Verify all 1,255 frames and 104 tags, using inclusive tag bounds and exported durations with monotonic deadlines. Match each clip’s intro, loop, hold and return behavior. DJ, Chill, Dance and the five agent activities each loop through 16 frames. Laptop repeats its last four frames. Dramatic flop keeps its stars and wobble moving until he gets up, without replaying the impact dust. Mirror the right-facing walk when traveling left.
- [x] Match the Windows double-click interval. A single click triggers Glitch jump at once and a second click interrupts it with Dramatic flop followed by Spring up. Drag starts pickup, loops while held and uses height-matched landing frames on a very short drag. Handle lost pointer capture and restore held poses after regular landings, including one picked from the menu during the fall.
- [x] Trigger the head-pat reaction on a horizontal pass and reversal inside the head area. Restore the previous held pose or automatic desktop or seated animation afterward. Shuffle curious ears, sneeze and visor reboot once per cycle without adjacent repeats.
- [ ] Preserve action priorities and transitions. Active clicks and held poses take precedence over music. Music takes precedence over rest, typing and roaming. Automatic rest begins after 60 seconds without input and uses the blanket from 10 pm to 6 am local time. Manual Walk remains available in Quiet mode.
- [x] Detect typing from raw keyboard notifications alone. Ignore the steady repeats of a held key by timing. Require ten events spanning at least 250 ms, reset the burst after a gap of at least 850 ms and leave laptop mode after three seconds without activity. Suppress typing briefly after click reactions. Unregister when both keyboard reactions are off, during quiet mode and while hidden. Only inspect keyboard packets when React to Print Screen is enabled.

- [x] Map local Codex and Claude Code hook events to agent poses. Count distinct active helpers per session, prioritize permission requests and handle completion, failure and interruption without storing hook payloads.
- [x] Connect and disconnect Claude Code and Codex from the menu. Preserve unrelated hooks, settings, key order, line endings and byte order mark, replace hooks of older copies in place, keep a backup, and refuse files that are invalid or changed meanwhile. Leave Codex's trust review to the user.
- [x] React to `--signal` with working, thinking, typing, building, subagent, subagents, waiting, done, failed and clear. Signals outrank music, rest, typing and roaming and yield to held poses, pickup and flight. Sustained signals expire after ten minutes. A click acknowledges waiting. Track senders separately with `--id` or `--hook`, showing announcements first, then waiting, then work activities. Allow opting out.
- [ ] Leave keyboard focus with the current app when Kimmix is clicked or dragged, and return it after his menu closes. Close on request while the menu is open. Keep animating behind the open menu without starting new idle actions.

## Companion behavior

- [x] Check pointer dwell, exit hysteresis, cooldown, mirror anchor, opt-out and interruption.
- [x] Check gaze direction, mirroring, dead zone and exit without changing idle playback. Check the cursor duck and circles in both directions against slow, sideways, reversed, paused and interrupted movement, with cooldowns and opt-out.
- [x] Check triggers, blocks, interruption and return poses for the tail wag, embarrassed recovery, sleepy peek, laptop doze and visor glitch. Previews earn no follow-up reaction.
- [x] Check that a nearby pointer holds the idle loop and idle decisions, interrupts automatic idle actions at once but not previews or held poses, loses interest when parked, lingers for a second on leaving and yields to rest, work signals, music, typing and input.
- [x] Check that on a window he looks in all four directions at the current frame of the seated loop, mirrored correctly, without turning, holding the loop or changing its timing.
- [x] Check that nudging his lower body while he sits gets him up, on a window and on the desktop. Check that a pointer passing across, a held pose, an open menu and gravity off leave him seated.
- [x] Check that petting him on a window plays the seated clip, never the standing one.
- [x] Check that he leans, wobbles and slips on a window moved by hand, with both facings, irregular ticks and the setting off. Check that resizing, snapping, small moves and windows moved by programs leave him seated, that a slip cannot land him back on the same window, and that dragging near him causes no gesture.
- [ ] Playtest the drag speeds for leaning, wobbling and slipping with a real mouse.
- [x] Check that he hangs in the air and looks down before falling when his window is closed, minimized or covered, that the window coming back in time keeps him seated, that asleep or walking he falls at once, and that a held pose survives.
- [x] Check the seated embarrassed recovery, cursor duck, dizzy reaction and visor glitch on a window, with the same settings and cooldowns as standing. Check that he never turns, that circling him is not taken for a pat or a nudge, and that standing clips do not play there.
- [x] Check the seated tail wag after a pat on a window, and the seated ear twitch that starts only on the first pose of the loop and keeps his gaze. Check that both give way to a click, nudge, work signal or lost window.
- [ ] Playtest watching, gaze, duck and dizzy thresholds with a real mouse, and review the new clips in the running app at 1× and 3×.
- [x] Check that a hard landing pauses automatic window jumps for 30 minutes, that another one restarts the wait, and that soft landings and the setting being off do not.
- [x] Check mood drift, throw streaks, pat and play events and compatibility with older settings.
- [x] Check exported companion timings, blink return deadline, twitch cancellation and hidden or stale deadlines.
- [x] Exercise Fetch on both sides, interrupted phases, work-area changes, timeout and prop styles and cleanup.
- [x] Exercise climbing on both sides with a native test window, including anchor movement, lost targets and seat transfer.
- [x] Verify Windows hit testing at the moving ball center, unchanged foreground focus, prop reuse and removal on Stop Play and fullscreen.
- [ ] Playtest pointer, mood and animation pacing across real mixed-DPI monitors and climbing behind overlapping windows.

## Gravity, perching and fullscreen

- [x] Default to Normal gravity. Preserve Off, Moon, Light, Normal and Heavy. Throwing, bounce, window landings, hard landings and targeted jumps are always on since v0.10.0. Match paused releases, flick throws, monitor work-area boundaries, panic falls, bounces, soft landings, hard flops and recovery. Allow free placement with gravity off.
- [x] Offer manual perching from the window list and snap near an exposed eligible title bar on release. Follow moving and resizing windows, play seated variants as appropriate and return to the previous desktop position on request. Closing, minimizing, maximizing, leaving too little clearance or covering a previously exposed seat for 1.2 seconds causes a fall with gravity on and desktop restoration with gravity off. Falling from sleep plays the sleepy tumble and startled wake-up.
- [x] Walk exposed ledges, hesitate and hop off. With gravity on, no held pose and Quiet mode off, aim for nearby ledges above or below on the same monitor and occasionally jump from the floor. Land gently on a planned target. Fall normally if it disappears.
- [x] Hide only for detected fullscreen on the pet’s monitor, including when focus is on another monitor. Ignore click-through overlays here and when choosing ledges. Keep the pet visible over normal maximized windows and while the pet has focus. Debounce normal hide checks and protect pickup, flight, landing, recovery and the first loop. Pause animation, keyboard and audio work while hidden, and resume when fullscreen ends or the option is disabled.

## Music and audio

- [ ] Poll Windows media sessions once per second for playing music or unspecified media. Skip video sessions, recover from disappearing players and keep detecting others when one fails. Preserve DJ, Chill and Dance, Off, manual previews and the saved automatic choice.
- [ ] Sync DJ scratch to the default multimedia output’s WASAPI loopback while enabled, including during a manual DJ pose. Show fresh BPM and return to original timing during silence or loss of a reliable beat. Preserve original timing for the other music poses. Keep samples local and in memory, with no microphone access, saved audio or transmission.
- [ ] Show the DJ deck output peak independently of beat sync. Match the cyan-to-pink fill, short peak hold and stepped decay. Restore the original deck lights when disabled. Recover from audio endpoint changes and release audio resources when the feature becomes inactive.

## Verification

- [x] Match the `--test` coverage for all clips, fractional scaling and settings round trips, clicks, pickup, patting, idle shuffle, typing opt-out and timeout, walk direction, music selection and loop boundaries, fullscreen, and native perch geometry. Exercise `--test-restart` separately.
- [x] Match the physics checks for each monitor’s floor, throw opt-out, all gravity strengths, wall reflection, panic, soft and hard impacts, covered edges, ledge hops, targeted jumps in both directions, target loss and falling from a sleeping perch to a lower platform and waking on impact.
- [ ] Match the synthetic audio checks for 72, 90, 120, 128, 150 and 180 BPM, phase and frame alignment, silence fallback, meter colors and peak decay. Also exercise actual media sessions, audio playback and endpoint changes.
- [x] Run visible `--test --test-drop` for a hard floor drop, with `--soft` for a soft floor drop and with `--seat` for a window landing. Check visibility and sprite color through the first loop, then confirm the expected idle or seated pose. Diagnostics leave settings untouched and save no screen images.
- [x] Run the 60-second `--audit` sequence. Measure frame timing and movement alongside cumulative CPU time, working set, private bytes and handles under the same conditions. Keep audit output separate for each run and leave user settings untouched.
