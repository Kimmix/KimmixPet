# Kimmix Desktop Pet for Windows x64

[Download Kimmix Desktop Pet for Windows x64](https://github.com/Kimmix/KimmixPet/releases/latest/download/KimmixPet-Windows-x64.exe) and double-click the file to start. No installer is required. Right-click Kimmix or the tray icon for settings and **Quit Kimmix**.

## Licensing

The [MIT License](LICENSE) covers the source code, scripts and software documentation. Kimmix reserves all rights to the [character artwork and assets](ASSETS-LICENSE.md). You may build and run the pet for free for personal, noncommercial use. To redistribute a build, replace the Kimmix assets or obtain written permission from Kimmix.

## Controls

- Click to jump at once, double-click to flop, drag and release to drop or throw. Rub back and forth over Kimmix's head to pat him, standing or sitting on a window. While he sits, nudge his bottom the same way and he gets up. On a window he walks a little way along it, away from the pointer. That needs gravity on.
- Right-click the sprite or tray icon for the menu, which is dark unless the Windows app mode is light. Left-click the tray icon to bring Kimmix to the pointer's monitor.
- **Play fetch** launches a ball. **Sit on a window** puts him on the window you choose.
- **Quiet mode** keeps him calm for 30 minutes, an hour or until you turn it off. He stays where he is and does not react to the pointer, music, typing or other programs. He may still fall asleep. You can still click, pat, drag and throw him. Only **Until I turn it off** lasts through a restart.
- Hold **Shift** while you right-click to add **Animations**, a preview of every clip. Some of them hold their pose. **Stop holding** at the top of the menu releases it.
- **Gravity** sets how fast he falls. With gravity off Kimmix stays where you put him.
- **Settings → Start with Windows** is off by default. Turning it on adds Kimmix to your own Windows startup apps, using the location of the file you are running. Turn it on again if you move the file.
- Sizes follow each display's scaling, so 2× looks the same on a 100% and a 200% display.
- **Settings → Laptop while typing** counts keyboard device notifications by timing alone. Holding one key down is recognized by its steady timing and does not count. **Settings → Hide during fullscreen** pauses animation, typing detection and audio analysis on the pet's monitor.
- **Music** follows Windows media sessions. Select Off or one of three responses. During DJ scratch, Kimmix analyzes the default multimedia output via WASAPI loopback to match the beat and show the output level, including other apps. No microphone input, saved audio or network transmission. Some players omit media metadata and irregular rhythms can produce half-time or double-time estimates.

The app saves settings in `%LOCALAPPDATA%\KimmixPet-Rust\settings.json`. An invalid value falls back to its default and the rest are kept. An unreadable file is copied to `settings.invalid.json`. Switches from versions before 0.10.0 that no longer exist are ignored. Restarting releases a held pose. Diagnostics and benchmarks leave preferences unchanged.

### New in 0.12.0

Hold **Shift** and right-click Kimmix. Open **Animations → Resting** for dreams or **Animations → Companion** for the other reactions. Put him on the desktop floor to preview Phantom itch.

- **Dream bubbles** appear during long daytime and blanket naps. Look for RAM, a cookie, a musical note or a fetch ball.
- **Visor cleaning** follows every third completed nose boop. Kimmix wipes away the smudge and gives you a suspicious look.
- **Ear adjustment** sometimes replaces his embarrassed look after a hard landing, on the floor or a window ledge.
- **Phantom itch** makes him crouch on the floor and scratch his ear three times with a hind paw.
- **Settings → React to Print Screen** is on by default and independent of typing. When idle, he poses after you release Print Screen. While enabled, the app checks incoming keyboard packets for Print Screen. It saves no keys and never reads or captures your screen. Turning this off leaves typing detection based solely on notification timing.

### New in 0.11.0

Hold **Shift**, right-click Kimmix and open **Animations → Companion** to try the new reactions. For hide and seek, use **Sit on a window** first. The high-five is available only while standing.

- **Nose boop** — Rest the pointer on the tip of his visor for 0.6 seconds, standing or seated. Move it away before trying again. Clicks still jump and double-clicks still flop.
- **Paw high-five** — Hold the pointer just above and in front of his visor for 0.8 seconds. He hops up to tap it.
- **Play dead** — A fast throw followed by a hard floor landing can make him play dead. Watch for the peek. He can do this once a minute.
- **USB** — He perks up when a USB device connects and looks puzzled when one disconnects. He ignores rapid repeats. Kimmix uses the event direction without reading device names, serial numbers or files.
- **Cursor stealing** — Occasionally he grabs a pixel copy of your pointer and runs away with it. The real pointer remains usable.
- **Hide and seek** — When his ears are all you can see above a window, hover over them briefly to find him. He peeks out on his own after 12 seconds.
- **RAM fishing** — While idle on the desktop floor, he occasionally casts a line and reels in green RAM, RGB RAM, a CPU, a tangled cable or rare golden RAM.

## Companion behavior

Kimmix has a few more surprises to discover. **This section gives them away.**

- **Pointer.** An idle Kimmix turns toward the pointer and perks up after a short hover. Move away before approaching again. A stationary pointer does not keep him awake. When the pointer comes close he stops walking, napping, hiding in his box or any other idle action, stands still and follows it with his visor, blinking now and then. He loses interest after it has been still for 15 seconds, and looks again when it moves. On a window ledge he stops walking and follows it with his eye while his tail and legs keep moving, but he does not turn around. Rush the pointer at his head and he ducks. Circle it around him three times within six seconds and he gets dizzy. Both work on a window too.
- **Small signs of life.** He blinks and twitches an ear now and then, and his visor rarely glitches while nothing is near. On a window his ear and visor do the same. He wags his tail after a head pat, on the desktop or on a window, looks embarrassed after a hard landing, peeks with one eye during a daytime rest, and nods off over the laptop when you pause after at least 20 seconds of typing. After a minute without input he rests, under a blanket between 10 pm and 6 am.
- **Mood.** Pats encourage him to stay nearby, finishing fetch gives him energy, and repeated throws briefly make him less social. These effects fade.
- **Fetch.** Start it while Kimmix stands on the desktop floor with gravity on. He chases the ball on the current display and brings it back. Choose **Stop fetch** or pick him up to end the game. The ball lets clicks through.
- **Moving windows.** Drag the window he sits on and he leans against the movement. Shake it and he wobbles. Yank it away hard and he slips off and falls. He only reacts while you move the window by hand, not when Windows snaps it or an app moves it. With gravity off he never slips.
- **Exploring windows.** With gravity on, Kimmix lands on windows, jumps between nearby ones and occasionally climbs a nearby unobstructed window edge to pull himself onto the ledge. Climbing needs a non-maximized window with its bottom near the desktop floor and room above and beside it. After a hard landing he does not jump to or climb windows by himself for 30 minutes. You can still put him on one. Restarting ends the wait.
- **Losing a window.** Kimmix leaves his perch when another window covers it for more than about a second. When his window goes away he hangs in the air for two seconds, looks down, and only then falls. If it comes back in time he stays seated. Asleep, he falls at once.

## Signals from other programs

Scripts, build tools and coding agents can tell the running pet what they are doing.

```powershell
& '.\dist\Kimmix Desktop Pet.exe' --signal done
& '.\dist\Kimmix Desktop Pet.exe' --signal building --id build
```

| Signal | Reaction | Ends |
| --- | --- | --- |
| `working` | Laptop | On that sender's next signal, or after 10 minutes |
| `thinking` | Thought bubble | Same as `working` |
| `typing` | Laptop with live code | Same as `working` |
| `building` | Welding | Same as `working` |
| `subagent` | High-five with one helper | Same as `working` |
| `subagents` | Mini squad with two or more helpers | Same as `working` |
| `waiting` | Curious ears, repeating | When you click Kimmix, on that sender's next signal, or after 10 minutes |
| `done` | Equalizer dance | After about 5 seconds |
| `failed` | Visor reboot | After about 5 seconds |
| `clear` | Back to normal | |

To preview the five agent animations, hold **Shift**, right-click Kimmix and open **Animations → Coding agents**. Choose **Stop holding** to resume normal behavior. Send an explicit activity with `--signal`, or use the hooks below to follow the agent automatically.

Add `--id` with any name to track several senders separately. When one finishes, Kimmix dances and then resumes the next active sender's animation. `waiting` takes priority over all work activities, and `done` does not cut off another sender's `failed`. Signals without `--id` share one sender, where the latest wins.

Signals take priority over music, typing, rest and roaming, but not over held poses, dragging or falling. During a fullscreen app each sender's latest signal waits until Kimmix is visible again. **Quiet mode** clears all current signals and ignores new ones until it ends.

The command does nothing and still exits with 0 when Kimmix is not running. An unknown name exits with 1. It uses a window message on the same desktop, with no network access. The message carries the signal and a number computed from the name, never the name itself.

### Local Codex and Claude Code hooks

Right-click Kimmix, open **Settings → Connect coding agents** and choose **Claude Code** or **Codex**. A check mark means that every event below reaches the copy of Kimmix you are running. Choose it again to disconnect. If you move the file, connect again to update its location.

- Connecting adds Kimmix's own hooks, and replaces those of older copies. Your other hooks and settings stay as they are. The previous version of the file is kept next to it as `settings.before-kimmix.json` or `hooks.before-kimmix.json`. A file that isn't valid JSON is left unchanged.
- **Codex needs one more step.** It skips new or changed hooks until you review and trust them in **Settings → Hooks** or with `/hooks` in the CLI.
- An agent shows as not found until its settings folder exists. `CLAUDE_CONFIG_DIR` and `CODEX_HOME` are respected.

Kimmix follows the agent unless he is in **Quiet mode** or holding a pose. A hook launches the packaged executable with `--agent-hook codex` or `--agent-hook claude` and pipes the event JSON to standard input. The hook process reads the event name, tool name and identifiers, sends a numeric message to the running Windows pet and exits. It doesn't launch a pet if you closed it, save hook payloads, or approve requests. The existing `--signal NAME --hook` form still accepts a session ID from standard input.

| Event | Animation |
| --- | --- |
| Prompt submitted, reading or other tools | Thought bubble |
| Editing, writing or applying a patch | Live editor |
| Shell or PowerShell tool | Welding, even for commands that don’t compile anything |
| One active helper in a session | High-five |
| Two or more active helpers in a session | Mini squad |
| Permission request | Curious ears |
| Turn ends, fails or is interrupted | Dance, reboot or clear, respectively. Only Claude Code reports the failure event here. |

Tool events update the pose before and after the call. Kimmix keeps that pose until another event arrives. Both start and stop events are needed to count helpers. A session can have one or more helpers even while they call tools. Session IDs are kept separate across apps. Stale work and helper records expire after ten minutes.

To set up the hooks by hand instead, register one command hook for each of `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PermissionRequest`, `SubagentStart`, `SubagentStop`, `Stop` and `Interrupt`. For Claude Code also include `PostToolUseFailure` and `StopFailure`. Use the absolute path of your packaged executable. For example, repeat the following event entry under the top-level `hooks` object with the event names above. Merge with existing commands and remove any older Kimmix handlers for the same events.

**[Codex](https://developers.openai.com/codex/hooks/)** reads `%USERPROFILE%\.codex\hooks.json` by default. Review and trust Kimmix in **Settings → Hooks** or use `/hooks` in the CLI. If the command changes, review it again.

```json
{
  "hooks": {
    "UserPromptSubmit": [{"hooks": [{"type": "command", "command": "C:/Pets/\"Kimmix Desktop Pet.exe\" --agent-hook codex", "timeout": 2}]}]
  }
}
```

**[Claude Code](https://code.claude.com/docs/en/hooks)** reads `%USERPROFILE%\.claude\settings.json` in local Code sessions, including the [desktop app](https://code.claude.com/docs/en/desktop). Its exec form passes the path and arguments separately. Open a fresh local Code session if an existing one misses the change. Local hooks don’t cover regular chats or cloud sessions.

```json
{
  "hooks": {
    "UserPromptSubmit": [{"hooks": [{"type": "command", "command": "C:/Pets/Kimmix Desktop Pet.exe", "args": ["--agent-hook", "claude"], "timeout": 2}]}]
  }
}
```

## Development

The release script builds **dist/Kimmix Desktop Pet.exe** with all 1,255 frames, 104 animation tags and the icon embedded. Use stable Rust for x86_64-pc-windows-msvc with MSVC C++ build tools and a Windows SDK. Run in this directory so Cargo picks up the static runtime configuration.

```powershell
.\Release.ps1
cargo fmt --check
cargo clippy --locked --release --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

GitHub runs the format, lint, unit test and release build checks on every push to `main` and every pull request. The native self-tests need an interactive desktop, so run those locally.

With PowerShell 7.4 or newer, `.\Smoke.ps1` checks saved preferences, duplicate instance prevention and clean shutdown in a temporary settings directory. Quit Kimmix first. The release script runs unit tests, builds the executable and runs the native self-test before copying it into dist. The app exits with nonzero status on diagnostic failure. To repeat the Windows tests, run the following on an interactive desktop. The endpoint test opens the current output device and queries media sessions. Drop tests display a temporary pet and sample pixels inside its bounds without saving screenshots.

```powershell
$exe = (Resolve-Path '.\dist\Kimmix Desktop Pet.exe').Path
foreach ($options in '--test','--test --test-restart','--test --test-endpoint','--test --test-drop','--test --test-drop --soft','--test --test-drop --seat') {
    $p = Start-Process -FilePath $exe -ArgumentList $options -PassThru -Wait
    if ($p.ExitCode -ne 0) { throw "Failed $options" }
}
```

## Sprite export

The repository includes the [editable master](Kimmix-Complete.aseprite), [development guide](AGENTS.md) and exported artwork in `assets/`. Regular builds and tests use these files directly. After editing `Kimmix-Complete.aseprite`, run the following from the project directory.

```powershell
.\Export.ps1
git diff --stat -- Kimmix-Complete.aseprite assets
```

The exporter uses Steam Aseprite by default. Pass `-Master` and `-Aseprite` to override the source and executable paths. It stages the ten-column sheet, frame metadata and icon before updating `assets/sheet.png`, `assets/frames.json` and `assets/pet.ico`. Review tag counts, transitions and tests after any animation change. Rebuild to embed changed assets. See [feature coverage](PARITY.md) and [performance results](benchmarks/README.md).
