# Kimmix Desktop Pet for Windows x64

Run **dist/Kimmix Desktop Pet Rust.exe**. The executable includes the 303-frame sprite sheet, 24 animation tags, icon and C runtime. It uses native Windows APIs and needs neither .NET nor Aseprite. A build from a fresh clone creates the executable with `.\Release.ps1`.

## Licensing

The [MIT License](LICENSE) covers the source code, scripts and software documentation. Kimmix reserves all rights to the [character artwork and assets](ASSETS-LICENSE.md). You may build and run the pet for free for personal, noncommercial use. To redistribute a build, replace the Kimmix assets or obtain written permission from Kimmix.

## Controls

- Click to jump, double-click to flop, drag and release to drop or throw. Rub back and forth over Kimmix's head to pat him.
- Right-click the sprite or tray icon to choose a size, preview animations, select music responses, change physics or perch on an eligible window. **Automatic** releases a held pose. Left-click the tray icon to bring Kimmix to the pointer's monitor.
- **Physics** controls gravity, throwing, bounce, hard landings, window landings and targeted jumps. With gravity disabled Kimmix stays where you put him. **Perch on window** works independently.
- **Laptop while typing** counts keyboard device notifications without retrieving key values. **Rest after 1 minute** uses the blanket between 10 pm and 6 am. **Hide during fullscreen** pauses animation, typing detection and audio analysis on the pet's monitor.
- **When music plays** follows Windows media sessions. Select Off or one of three responses. While DJ scratch is active, beat sync analyzes the default multimedia output via WASAPI loopback, including other apps. The level meter works independently. No microphone input, saved audio or network transmission. Some players omit media metadata and irregular rhythms can produce half-time or double-time estimates.

On first launch the app reads existing C# preferences if present. It writes only to `%LOCALAPPDATA%\KimmixPet-Rust\settings.json`. Restart returns to Automatic. Rust uses a separate single-instance guard so both versions can coexist. Quit one from its tray menu to avoid duplicate pets. Neither diagnostic mode nor the benchmark saves preferences.

## Development

Use stable Rust for x86_64-pc-windows-msvc with MSVC C++ build tools and a Windows SDK. Run in this directory so Cargo picks up the static runtime configuration.

```powershell
.\Release.ps1
cargo fmt --check
cargo clippy --locked --release --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

With PowerShell 7.4 or newer, `.\Smoke.ps1` checks migration, duplicate instance prevention and clean shutdown in a temporary settings directory. Quit the Rust pet first. The release script runs unit tests, builds the executable and runs the native self-test before copying it into dist. The app exits with nonzero status on diagnostic failure. To repeat the Windows tests, run the following on an interactive desktop. The endpoint test opens the current output device and queries media sessions. Drop tests display a temporary pet and sample pixels inside its bounds without saving screenshots.

```powershell
$exe = (Resolve-Path '.\dist\Kimmix Desktop Pet Rust.exe').Path
foreach ($options in '--test','--test --test-restart','--test --test-endpoint','--test --test-drop','--test --test-drop --soft','--test --test-drop --seat') {
    $p = Start-Process -FilePath $exe -ArgumentList $options -PassThru -Wait
    if ($p.ExitCode -ne 0) { throw "Failed $options" }
}
```

## Sprite export

The repository includes the [editable master](Kimmix-Complete.aseprite), [development guide](AGENTS.md) and exported artwork in `assets/`. Regular builds and tests use these files directly. After editing `Kimmix-Complete.aseprite`, run the following from the Rust project directory.

```powershell
.\Export.ps1
git diff --stat -- Kimmix-Complete.aseprite assets
```

The exporter uses Steam Aseprite by default. Pass `-Master` and `-Aseprite` to override the source and executable paths. It stages the ten-column sheet, frame metadata and icon before updating `assets/sheet.png`, `assets/frames.json` and `assets/pet.ico`. Review tag counts, transitions and tests after any animation change. Rebuild to embed changed assets. See [feature coverage](PARITY.md) and [performance results](benchmarks/README.md).

## Reproduce the comparison

Only this optional comparison requires the sibling C# project and .NET SDK.

Build the C# project with `dotnet build ..\KimmixPet\KimmixPet.csproj -c Release` and run `.\Release.ps1`. Then run `.\benchmarks\Compare.ps1`. Allow about six minutes. It starts three alternating pairs with a separate output directory per run under `benchmarks/` and generates summary.csv. The built-in `--audit` uses the original 60-second fixed sequence at 2×. Run it in an empty directory, since it writes timings.csv and samples.csv. Frame assignment times describe application behavior and exclude compositor presentation latency.
