# KimmixPet companion behavior plan

**Status** — C1, M1, D1, T1 and W1 are implemented in the Windows build. E1 remains a backlog of optional extensions. Paths are relative to KimmixPet.

## Integration record · 28 December 2026

- The Aseprite master has 403 frames in 34 tags. The five new tags are appended in the order listed below. The original 383 rendered frames, timings and tag ranges were compared before integration. Local playback preview is in `Review/Companion.gif`.
- Pointer awareness, mood and idle details default on. Window climbing defaults off. Fetch starts from Play in Automatic mode on the desktop floor. The menu explains unavailable states.
- The three-throw streak triggers a quiet period throughout the 14-second annoyance decay, so the reaction is still visible after landing. Affection biases staying near the pointer. It never shortens the cursor cooldown.
- Formatting, strict Clippy, release compilation, native self-test and hard, soft and seated drops passed. The Rust suite passed 52 tests. The separate startup registry round-trip failed at the initial deletion of a missing test value. The Windows executable was copied to dist after a separate build, native checks and isolated smoke test. The standard release script stops at the registry test in this environment.
- Verification rerun confirmed access denied for the startup registry operation (Windows error 5) and live media sessions (0x80070005). The other 52 Rust tests passed 30 consecutive runs after isolating the keyboard fixture from random blinks. Five consecutive native restart checks passed. The smoke test used isolated settings and verified duplicate suppression and companion preferences.
- Windows hit testing through the opaque center of the moving Fetch ball reached the test window beneath it. Focus, reuse, cleanup, fullscreen cancellation and restore passed. Only one physical display was available. Mixed-DPI hardware and subjective pacing remain unverified.
- A short 12-second idle comparison at 2x with roaming, typing, music and rest off measured 64.0 million process cycles with companion switches off and 73.7 million with them on. Working sets were 21.5 and 20.7 MiB respectively. These single samples cannot establish a stable performance difference. Wakeups were not measured.
- The original assignment below is retained as implementation history. Future work should select an individual E1 extension, with its own acceptance criteria.

**Goal** — Kimmix notices the user, develops short-lived preferences, plays on request and explores windows without interrupting work. A quiet desktop should stay quiet.

## Original first assignment for the coding subagent

> Work in the KimmixPet repository root. Read AGENTS.md, README.md, PARITY.md and this plan. Check git status and inspect existing diffs before editing. Implement C1 only, including its tests. Use the existing CURIOUS animation. Own src/behavior.rs, a new src/awareness.rs if useful, and the minimum wiring in src/main.rs and src/menu.rs. Reuse native::cursor(). Preserve unrelated changes, especially Connect coding agents. Leave artwork, generated files, hook configuration and packaging untouched. Report changed paths, checks run, untested scenarios and tuning decisions to the lead.

## How to assign subsequent work

Assign one numbered task at a time. Use the same project brief, replacing C1 and its file list with the selected task's scope. The lead owns integration, shared-file conflict resolution, art and final verification. Follow AGENTS.md for roles and tooling. No concurrent edits to shared files. Each task should work on its own once its listed dependencies land.

| Task | Depends on | Coding scope under src/ | First visible result |
|---|---|---|---|
| C1 Cursor | Existing sprites | behavior, awareness, main, menu | Turns toward a nearby pointer and perks up |
| M1 Mood | C1 | behavior, mood, main, menu | Recent play or pats affect the next idle choice |
| D1 Details | C1 and approved blink art | behavior, menu, inventory checks | Occasional blink and ear twitch |
| T1 Fetch | C1 and ball art | toys, native, render, behavior, main, menu, physics | A ball bounces and Kimmix retrieves it |
| W1 Climbing | C1 and climb art | physics, behavior, main, menu, native if needed | Climbs a clear side onto an exposed ledge |
| E1 Extensions | Relevant task above | Same owner as parent task | One additional interaction per assignment |

Module names without existing files are proposals. All timing and distance values below are starting points for playtesting.

## Shared behavior contract

- Keep the current input, flight, landing, held pose, signal, music, typing and rest priorities intact. Add ambient choices only where tick_automatic would otherwise idle or roam. Re-evaluate current state on completion. Never restore an obsolete pose.
- A menu pauses new decisions. Pickup interrupts immediately. Fullscreen hiding suspends sampling and hides props. Clear stale targets on resume. Finish or safely detach physical attachments before switching to an incompatible pose.
- A requested toy may replace idle or roaming. Disable Play while incompatible activity owns the pet. If a signal, held pose, typing, music or rest takes over, end play and remove props. Keep click-to-acknowledge, jump, double-click flop, head pats and throwing unchanged.
- Use existing monotonic deadlines, scale and work-area helpers. Use screen coordinates for geometry and sprite-relative units for thresholds. Never inject input, move the pointer, take foreground focus or modify another application window.
- Add independent preferences for cursor awareness, mood, idle details and window climbing as each ships. Suggested defaults are on for subtle reactions and off for climbing. Toys start only on request. Test old settings with missing fields and round-trip all existing preferences.
- Keep transient state in memory. No cursor history on disk, key values, screenshots, telemetry or new network services. Avoid a second high-frequency timer or continuous window enumeration.

## C1 — Cursor awareness

1. In Automatic idle, sample the pointer at most every 100 ms using the existing update loop. Measure from the visor in displayed sprite widths. Ignore other monitors. Skip sampling when disabled, hidden, asleep, dragging, playing or in a menu.
2. Enter attention within 1.5 widths after 250 ms of dwell. Exit beyond 2 widths. Require a horizontal offset above 0.15 widths to change facing. Use existing facing logic only if the feet or seat stay anchored. Skip unsupported seated poses.
3. Play CURIOUS once per approach with an 8-second cooldown. Require exit before rearming. Never reset the inactivity timer or count proximity as a pat. Do not chase by default.
4. Test with injected times and points. Cover brief pass, sustained hover, center jitter, boundary oscillation, exit and return during cooldown, disabled state, DPI change, negative monitor coordinates and interruption by a real pat. A stationary cursor must allow normal rest.

**Later** — Add visor gaze left, right, up and down, a quick duck on fast approach and dizziness after repeated circles. Require approved art and distinct gesture tests. Suppress gestures during a pat or drag.

## M1 — Personality and mood

Keep Kimmix curious, playful and quick to forgive. Implement a pure update function with elapsed time and discrete events. Start with three bounded values from 0 to 100. Derive boredom from quiet time and sleepiness from existing rest rules. Avoid a second sleep scheduler.

| Value | Initial | Events | Effect above 65 |
|---|---:|---|---|
| Energy | 50 | Completed play +20, hard landing −10 | More eligible walks or hops |
| Affection | 50 | Completed pat +10, at most once per 5 seconds | More attention when the pointer is nearby |
| Annoyance | 0 | Third user throw within 20 seconds +70 | Briefly turn away or choose quiet idle |

Move energy and affection toward 50 by 5 points per minute. Reduce annoyance by 5 points per second. Count throws at release, never on every bounce. Reset the throw counter after a trigger. Annoyance takes precedence over affectionate reactions and never blocks direct input. Disabling mood resets modifiers.

Modify eligible choices only, for example by doubling a walk's baseline weight. Preserve the existing CURIOUS, SNEEZE and REBOOT shuffle and no-repeat rule. Do not bypass Roam, gravity or window settings. No hunger, penalties for absence or mandatory care.

**Tests** — Use fixed draws and a fake clock. Check bounds, decay across long gaps, identical results at different tick rates, event deduplication, neutral behavior when disabled and no spontaneous movement when Roam is off.

## D1 — Small signs of life

- Start with occasional blinking during standing idle. Add ear twitches next. Choose one deadline per idle interval, never a random roll per rendered frame. Try 12–30 seconds between blinks and 45–90 seconds between twitches. Discard missed reactions after an interruption.
- Keep one reaction active at a time. Give approaching cursors precedence over scheduled details. Preserve the current idle shuffle and rest deadline.
- Later add tail wagging after a pat, embarrassed recovery after a hard flop, a sleepy peek, dozing at the laptop and a rare visor glitch. Pick one at a time and test its return pose. Never replace protected landing frames or active work signals.
- Test starvation of normal roaming, immediate pickup, menu interruption, hidden/resume behavior and no rapid catch-up after a long pause.

## T1 — Interactive toys

**First toy** — Play → Fetch. Require Automatic, Roam and gravity for this first version. Start from the floor on the current monitor. Show why unavailable in the menu when conditions prevent play.

1. Launch one small ball toward clear space within the work area. Use a transparent, non-activating, click-through prop separate from the pet's hit area. Never capture clicks on unrelated apps.
2. Simulate a short arc with damped floor and boundary bounces. Stop below a speed threshold. Reuse existing physics helpers where practical. Keep toy motion separate from pet flight.
3. Kimmix walks to the settled ball, carries it back to the launch position, drops it and resumes Automatic. Mirror the carry anchor with facing. End after 15 seconds if unreachable.
4. Stop Play, pickup, fullscreen, display removal, shutdown and higher-priority activity must all remove the prop. Repeated starts must never accumulate windows or timers.

**Tests** — Both screen edges, small work area, mixed DPI, slow frame, timeout, cancel in each phase, underlying app clicks and repeated start/stop. Verify the prop disappears on exit.

**Next toys** — RAM snack with a happy visor, a cardboard sleeping box, a short laser-dot chase, a spring launch and a temporary mini clone. Reuse the single active toy lifecycle. Add pointer-directed tossing only with a dedicated gesture that leaves normal dragging intact.

## W1 — Expanded window interactions

1. Start with a single side climb in Automatic roaming. Require climbing, gravity, window landings and targeted jumps enabled. Reuse physics.rs window eligibility, coverage, work-area and perch checks. Select a nearby exposed side with a reachable top and enough clearance for the full sprite.
2. Approach → grip → climb → pull up → existing seated state. Maintain a window-relative paw anchor. Revalidate the handle, exposed path and destination during movement. Keep ordinary ledge walking and hops available.
3. Follow modest window motion. If the window disappears, minimizes, becomes obstructed, moves monitors or jumps beyond reach, release into existing fall logic. With gravity off restore safe placement. Pickup takes ownership immediately. Never leave a floating climbing pose.
4. Test mirrored sides, blocked path, resize, negative coordinates, DPI changes, target loss at each phase, toggling gravity and successful seat transfer. Run all three native drop scenarios.

**Later** — Corner peek, underside hang, monitor-edge slide, balancing on a moving window and a startled slip. Reuse the same attachment checks. Moving-window reactions must never change the real window's position.

## Art handoff for the lead

C1 and M1 can ship with existing art. For later phases inspect Kimmix-Complete.aseprite and assets/frames.json first. Draft contracts below are for review before coding. Frame times are milliseconds in playback order.

| Proposed asset | Frames and timing | Playback and exit |
|---|---|---|
| BLINK | 4 · 60/80/60/80 | Idle one-shot, return to current Automatic choice |
| EAR_TWITCH | 4 · 80/60/80/100 | Idle one-shot, same exit |
| BALL | 1 · 100 | Prop only, hold frame 0 until cleanup |
| CLIMB | 6 · 100 each | Loop from frame 0 while attached, then pull up |
| PULL_UP | 5 · 100/100/120/100/100 | One-shot into existing seat, detach on target loss |

Confirm prop export and carry offsets before T1. Keep prop frames out of pet animation previews. Review each new clip at 1x and enlarged, including mirrored anchors, interruption and return. Lead handles master edits, previews, Export.ps1 and inventory changes with the coding owner. Never hand-edit exports.

## Completion checklist for each assignment

- [ ] Check project instructions and local diffs. Preserve all unrelated work.
- [ ] Add deterministic tests for success, cancellation and preference changes. No real sleeps in state-machine tests.
- [ ] Lead runs the full AGENTS.md sequence from the project root, including formatting, locked release Clippy, tests, build and native self-test. Use README.md drop scenarios for physics changes.
- [ ] Manually check 1x and 3x, mixed-DPI monitors, fullscreen resume, held poses, pending signals, music, typing, rest and focus preservation. Compare idle CPU and wakeups against the baseline for new polling or rendering.
- [ ] Update README.md controls and PARITY.md coverage. Mark manual-only items accurately. Report changed files, evidence, remaining risks and whether packaging changed. Keep release packaging separate.
