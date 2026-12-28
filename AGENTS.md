# Kimmix Desktop Pet development

**KimmixPet/ is the primary project.** Use it for new features, fixes, tests, performance work and releases. Read `README.md` and check `git status` before making changes. All paths below are relative to the repository root, which contains this guide and the editable artwork.

## Who does what

This guide applies to every coding agent. Follow the roles below and use the model listed for the tool you are running in.

| Role | Codex | Claude Code | Other tools |
| --- | --- | --- | --- |
| **Lead artist and reviewer** | GPT-6.3 Astra, medium reasoning | The session's model, Opus recommended | The strongest available model that can view images |
| **Coding subagent** | GPT-6.2 Sol, medium reasoning | Sonnet, medium effort | A capable, lower-cost coding model |

- **The lead** keeps sprite design, Aseprite edits, pixel-drawing Lua, timing, expressions and visual approval. If the session uses a model other than the one listed or recommended for the lead, tell the user before starting sprite work. This file cannot switch the session's model.
- **The coding subagent** takes bounded Rust implementation, bug fixes and regression tests. Use low reasoning or effort for straightforward edits. Include the project path, this guide, the relevant user instructions, allowed files, expected behavior and test criteria in the brief.
- **Starting the subagent.** In Codex, use `fork_turns="none"` and `model="gpt-6.2-sol"`. In Claude Code, call the Agent tool with `subagent_type: "general-purpose"`, `model: "sonnet"` and `effort: "medium"`. Avoid `"fork"`, which ignores the model setting. If the tool has no subagents or the listed model is unavailable, the lead does the coding and says so in the handoff.
- Use one coding agent by default for implementation. Skip delegation for art-only work and simple documentation edits. Split independent coding tasks only when file ownership is clear. Assign a single owner to each shared file, especially `src/main.rs` and `Cargo.toml`.
- The lead reviews the actual changes, resolves cross-feature issues, exports assets and runs the integrated checks. Have the coding agent report changed files, checks run and remaining uncertainties. Keep build, export and publish steps sequential in this shared workspace.

## When the PC needs setup

If a required tool is missing, outdated, misconfigured, blocked by permissions or would require a slow fallback, stop that step. Explain what is wrong and why it matters, give exact Windows 11 setup steps or PowerShell commands, then wait for the user's confirmation before retrying. No partial installs or slower substitutes. Subagents should report the blocker to the lead immediately.

## Sprite workflow

1. Start from `Kimmix-Complete.aseprite`, the editable master. Inspect nearby animations in the master for proportions, palette, outline, visor expressions and movement. Preserve unrelated layers, tags and timings.
2. Create `Review/` locally for working copies and previews. Keep the original recoverable before updating the master. Older references in `../KImmixRef/`, `../Review/` and `../WIP Archive/` are optional. Check frame assumptions before reusing old Lua scripts.
3. Match the 80 × 68 transparent canvas. Reuse existing parts where appropriate. Keep pixels crisp, align planted feet or the seat, and check ears and tail for clipping. Use nearest-neighbor scaling for enlarged previews.
4. Review a looping GIF at playback speed and a frame strip at enlarged scale. Check the first-to-last transition, unintended jitter, stray pixels and readability at 1×. For one-shot reactions, check entry and return to the next pose. Link the preview in the handoff.
5. Integrate the reviewed change into the master. Append new tags unless reordering is intentional. Run `Export.ps1` after master changes. It writes `sheet.png`, `frames.json` and `pet.ico` directly into `assets/`. Never hand-edit these files.

From the repository root in PowerShell, export the tracked master with the command below. The defaults use `Kimmix-Complete.aseprite` and Steam Aseprite. Use `-Master` or `-Aseprite` for alternate paths. Review the asset diff and commit the master and changed exports together with any corresponding Rust changes.

```powershell
.\Export.ps1
```

## Art and code handoff

Give the coding agent the exact tag, frame count, timing, loop start or one-shot ending, trigger, interruption rules and return pose. Agree on those details before parallel work. The agent can implement behavior against this description while the lead draws.

The current export has **666 frames in 62 tags**, ending in `PERCH_SLIP_FORWARD`. Aseprite Lua frame numbers start at 1. JSON tag ranges start at 0 and include both endpoints. Check actual ranges and durations in `assets/frames.json`. When the layout changes, update the inventory assertions in `src/behavior.rs`, related checks and documentation together.

Example coding brief for a hypothetical blink feature

> Read AGENTS.md and README.md. Own only src/behavior.rs and src/menu.rs. Add BLINK as a four-frame one-shot using exported durations. Trigger only during automatic idle, allow pickup to interrupt, and return to idle on completion. Add a menu preview and test both completion and interruption. Leave artwork, exports and release builds to the lead. Report any assumptions.

## Rust app changes and verification

- Use PowerShell from the repository root so Cargo reads `.cargo/config.toml`. Use stable Rust for Windows x64 MSVC, Visual C++ build tools and a Windows SDK. Keep generated files in `target/` and `dist/` out of source edits.
- Start in `src/main.rs` for shared state and settings, `behavior.rs` for playback and interactions, `physics.rs` for movement and perching, `native.rs` for Windows events and fullscreen handling, `menu.rs` for commands, `signal.rs` for `--signal` reactions, `connect.rs` for Connect coding agents, `startup.rs` for Start with Windows, and `render.rs` for sprite drawing. Audio lives in `src/audio.rs` and `src/audio/`. See `src/check.rs` and the feature modules for checks.
- Preserve manual poses, Automatic mode and the user's preferences. The app saves preferences to `%LOCALAPPDATA%\KimmixPet-Rust\settings.json`. Keep keyboard detection limited to activity notifications. Analyze audio locally in memory. Never log typed keys or save captured audio.
- For code or embedded asset changes, run these checks before packaging. For documentation-only edits, verify affected paths and commands without rebuilding.

```powershell
$target = 'x86_64-pc-windows-msvc'
cargo fmt --check
if ($LASTEXITCODE -ne 0) { throw 'Formatting check failed' }
cargo clippy --locked --release --all-targets --target $target -- -D warnings
if ($LASTEXITCODE -ne 0) { throw 'Clippy failed' }
cargo test --locked --release --target $target
if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed' }
cargo build --locked --release --target $target
if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
$exe = (Resolve-Path ".\target\$target\release\kimmix-pet.exe").Path
$test = Start-Process -FilePath $exe -ArgumentList '--test' -WindowStyle Hidden -PassThru -Wait
if ($test.ExitCode -ne 0) { throw "Self-test failed with exit code $($test.ExitCode)" }
```

- Test affected interactions in the app. For landing changes, run the hard, soft and seated `--test --test-drop` scenarios in the README. For audio integration use `--test --test-endpoint`. For performance work run `--audit` in a fresh directory. Use `benchmarks/Run.ps1` for three consecutive runs.
- When delivering a release, quit the running pet cleanly before replacing its executable. Run `.\Release.ps1` to test, build, run the native self-test and package `dist/Kimmix Desktop Pet.exe`. Use `.\Smoke.ps1` with PowerShell 7.4 or later for isolated startup and settings checks while the pet is closed.
- Report changed files, checks passed, untested behavior and whether the packaged executable was updated.
