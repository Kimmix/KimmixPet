# Kimmix Desktop Pet for Windows x64

[Download Kimmix Desktop Pet for Windows x64](https://github.com/Kimmix/KimmixPet/releases/latest/download/KimmixPet-Windows-x64.exe) and double-click the file to start. No installer is required. Right-click Kimmix or the tray icon for settings and **Quit Kimmix**.

## Licensing

The [MIT License](LICENSE) covers the source code, scripts and software documentation. Kimmix reserves all rights to the [character artwork and assets](ASSETS-LICENSE.md). You may build and run the pet for free for personal, noncommercial use. To redistribute a build, replace the Kimmix assets or obtain written permission from Kimmix.

## Controls

- Click to jump at once, double-click to flop, drag and release to drop or throw. Rub back and forth over Kimmix's head to pat him.
- Right-click the sprite or tray icon to choose a size, preview animations, select music responses, change physics or perch on an eligible window. **Automatic** releases a held pose. Left-click the tray icon to bring Kimmix to the pointer's monitor.
- **Physics** controls gravity, throwing, bounce, hard landings, window landings and targeted jumps. With gravity disabled Kimmix stays where you put him. **Perch on window** works independently. Kimmix leaves his perch when another window covers it for more than about a second.
- **Start with Windows** is off by default. Turning it on adds Kimmix to your own Windows startup apps, using the location of the file you are running. Turn it on again if you move the file.
- Sizes follow each display's scaling, so 2× looks the same on a 100% and a 200% display.
- **Laptop while typing** counts keyboard device notifications without retrieving key values. Holding one key down is recognized by its steady timing and does not count. **Rest after 1 minute** uses the blanket between 10 pm and 6 am. **Hide during fullscreen** pauses animation, typing detection and audio analysis on the pet's monitor.
- **When music plays** follows Windows media sessions. Select Off or one of three responses. While DJ scratch is active, beat sync analyzes the default multimedia output via WASAPI loopback, including other apps. The level meter works independently. No microphone input, saved audio or network transmission. Some players omit media metadata and irregular rhythms can produce half-time or double-time estimates.

The app saves settings in `%LOCALAPPDATA%\KimmixPet-Rust\settings.json`. An invalid value falls back to its default and the rest are kept. An unreadable file is copied to `settings.invalid.json`. Restarting returns Kimmix to Automatic mode. Diagnostics and benchmarks leave preferences unchanged.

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

To preview the five agent animations, right-click Kimmix and open **Animations**. Choose **Automatic** to resume normal behavior. Your integration must send the activity it wants to display. Kimmix doesn't count subagents or inspect what you type.

Add `--id` with any name to track several senders separately. When one finishes, Kimmix dances and then resumes the next active sender's animation. `waiting` takes priority over all work activities, and `done` does not cut off another sender's `failed`. Signals without `--id` share one sender, where the latest wins.

Signals take priority over music, typing, rest and roaming, but not over held poses, dragging or falling. During a fullscreen app each sender's latest signal waits until Kimmix is visible again. **React to signals** in the menu turns the feature off, and **Automatic** clears all current signals.

The command does nothing and still exits with 0 when Kimmix is not running. An unknown name exits with 1. It uses a window message on the same desktop, with no network access. The message carries the signal and a number computed from the name, never the name itself.

To connect Claude Code, merge these [hooks](https://code.claude.com/docs/en/hooks) into `~/.claude/settings.json` with the full path to your copy of the app. `PostToolUse` brings the laptop back after you approve a request. `--hook` reads the session ID that Claude Code passes to each hook, so several sessions are tracked separately.

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "C:/Path/To/Kimmix Desktop Pet.exe", "args": ["--signal", "working", "--hook"], "async": true }] }],
    "PostToolUse": [{ "hooks": [{ "type": "command", "command": "C:/Path/To/Kimmix Desktop Pet.exe", "args": ["--signal", "working", "--hook"], "async": true }] }],
    "PermissionRequest": [{ "hooks": [{ "type": "command", "command": "C:/Path/To/Kimmix Desktop Pet.exe", "args": ["--signal", "waiting", "--hook"], "async": true }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "C:/Path/To/Kimmix Desktop Pet.exe", "args": ["--signal", "done", "--hook"], "async": true }] }],
    "StopFailure": [{ "hooks": [{ "type": "command", "command": "C:/Path/To/Kimmix Desktop Pet.exe", "args": ["--signal", "failed", "--hook"], "async": true }] }],
    "Interrupt": [{ "hooks": [{ "type": "command", "command": "C:/Path/To/Kimmix Desktop Pet.exe", "args": ["--signal", "clear", "--hook"] }] }]
  }
}
```

## Development

The release script builds **dist/Kimmix Desktop Pet.exe** with all 383 frames, 29 animation tags and the icon embedded. Use stable Rust for x86_64-pc-windows-msvc with MSVC C++ build tools and a Windows SDK. Run in this directory so Cargo picks up the static runtime configuration.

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
