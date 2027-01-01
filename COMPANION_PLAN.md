# KimmixPet companion behavior plan

See the [feature roadmap](ROADMAP.md) for new ideas and suggested priorities.

## Little signs of life · v0.12.0

The [five reactions](README.md#new-in-0120) add 306 frames and 17 tags for a total of 1,255 frames and 104 tags. Phantom itch uses the crouching hind-paw animation. Its four-frame scratch plays three times between the crouch and recovery. The upper ear moves with the lower ear while both horns stay fixed to the skull. The Print Screen setting is independent of typing and checks for key release without saving key values or capturing images.

## Companion update · v0.11.0

The approved sprite set adds 283 frames across 25 tags, bringing the master to 949 frames and 87 tags. The [seven interactions](README.md#new-in-0110) share the **Animations → Companion** menu. Boops and USB reactions have seated variants. High-five is standing-only and uses the short-arm hopping pose. Cursor stealing uses the revised lunge and carry poses. The older version notes below describe their respective releases.

**Status** — C1, M1, D1, T1 and W1 are implemented in v0.6.0. The eight v0.7.0 reactions below ship in v0.7.0. Watching the pointer, the window jump rest and the dizzy loop ship in v0.7.1. The wide surprised eye ships in v0.7.2. Looking at the pointer from a window and getting up when nudged ship in v0.8.0. Seated petting, the tail wag and the ear twitch ship in v0.8.1. The last four seated reactions ship in v0.8.2. The pause in the air when his window goes away ships in v0.8.3. Balancing on a moving window and slipping off ship in v0.9.0. The shorter menu and Quiet mode ship in v0.10.0. Older sections below still name switches that v0.10.0 removed. Gesture tuning still needs playtesting. Paths are relative to KimmixPet.

## Recommended v0.7.0 scope

Make Kimmix more expressive during ordinary desktop use. The table preserves the original priority order and estimates. The triggers describe the intended behavior. The built values are listed under Code integration.

| Priority | Reaction | Estimated frames | Intended trigger and return |
|---|---|---:|---|
| 1 | Directional visor gaze | 8–16 | Look left, right, up or down at the nearby pointer. Keep breathing in sync and return to neutral when it leaves. |
| 2 | Tail wagging | 6–8 | Wag once after a completed head pat, then resume Automatic. A preview or interrupted pat earns no extra reaction. |
| 3 | Cursor duck | 6–8 | Duck once when the pointer rushes toward the visor, then straighten up. Ignore ordinary passes and slow approaches. |
| 4 | Dizzy reaction | 8–12 | React after repeated circles in either direction. Recover to idle and let the gesture cool down. |
| 5 | Sleepy peek | 6–8 | Briefly open an eye during daytime sleep and settle back into the same pose. Leave blanket sleep alone. |
| 6 | Laptop dozing | 8–12 | Nod off during a pause after sustained typing. Wake on renewed activity and close the laptop if typing ends. |
| 7 | Embarrassed recovery | 8–12 | After a hard landing, finish the existing flop and spring-up before reacting. Skip soft drops and deliberate double-click flops. |
| 8 | Rare visor glitch | 4–6 | Briefly distort the display during quiet standing idle, then restore it. Keep the existing reboot and signal animations distinct. |
| | **Original estimate** | **54–82** | **Eight reactions** |

### Sprite handoff · 28 December 2026

GPT-6.3 Astra Medium drew the eight reactions in Aseprite. [Companion07.aseprite](art/v0.7.0/Companion07.aseprite) is a separate editable copy. See the [playback preview](art/v0.7.0/Reactions.gif) and [native-size frame strip](art/v0.7.0/Reactions1x.png). The strip has one row per tag in the order below, with unused cells blank. The gray background is for review only.

**Artwork.** The copy has 499 frames and 45 tags on the original 80 × 68 canvas. It adds 96 frames across 11 tags. The gaze variants use 40 frames because each direction preserves all ten poses of the idle loop. The other seven clips use 56 frames in total.

Frame numbers below are inclusive. Aseprite starts at 1. The JSON export starts at 0. Durations are in milliseconds, in playback order.

| Tag | Aseprite | JSON | Frame durations | Playback |
|---|---:|---:|---|---|
| `GAZE_LEFT` | 404–413 | 403–412 | 10 × 100 | Match the current idle frame |
| `GAZE_RIGHT` | 414–423 | 413–422 | 10 × 100 | Match the current idle frame |
| `GAZE_UP` | 424–433 | 423–432 | 10 × 100 | Match the current idle frame |
| `GAZE_DOWN` | 434–443 | 433–442 | 10 × 100 | Match the current idle frame |
| `DUCK` | 444–449 | 443–448 | 60, 60, 120, 100, 80, 80 | Once, then idle |
| `DIZZY` | 450–459 | 449–458 | 10 × 100 | Once, then idle |
| `WAG` | 460–467 | 459–466 | 8 × 90 | Once after PAT, then idle |
| `PEEK` | 468–475 | 467–474 | 120, 100, 100, 250, 250, 100, 100, 120 | Once, then the last SIT frame if still asleep |
| `LAPTOP_DOZE` | 476–485 | 475–484 | 150, 150, 150, 200, 250, 300, 250, 150, 100, 100 | Once, then resume typing or idle |
| `EMBARRASSED` | 486–493 | 485–492 | 100, 100, 150, 200, 200, 150, 100, 100 | Once after STAND_D, then idle |
| `GLITCH` | 494–499 | 493–498 | 60, 60, 60, 80, 60, 100 | Once, then idle |

For gaze, select the same frame offset as IDLE and keep the existing frame deadline. Swap left and right when mirroring the sprite. Up and down stay unchanged.

**Verified in Aseprite.** All 403 original frames, timings, tags, layers and cel positions match the v0.6.0 master. Gaze changes stay within the visor region. The transition checks use Aseprite frames 1 (IDLE), 24 (SIT), 65 (LAPTOP) and 79 (STAND_D). See the [3× frame strip](art/v0.7.0/Reactions3x.png) for pixel review. The 14.88-second GIF includes review pauses that are absent from the clips.

### Code integration · 28 December 2026

All eight reactions are wired in. The reviewed artwork is now the master and the exported assets, with 499 frames in 45 tags. No new sprites were needed.

| Reaction | Setting | Trigger as built |
|---|---|---|
| Gaze | Notice nearby pointer | Drawn over IDLE at the same frame offset. Starts within 1.5 sprite widths, ends beyond 2, neutral within 0.15. Off while annoyed. |
| Duck | Notice nearby pointer | Pointer closes on the head at 6 widths per second or faster from at least 1 width away. 10-second cooldown. |
| Dizzy | Notice nearby pointer | Three full circles within 6 seconds, either direction. 20-second cooldown. |
| Wag | Idle details | After a completed pat on the desktop floor. Skipped while annoyed or busy. |
| Embarrassed | Idle details | After the flop and spring-up from a hard landing on the desktop floor. |
| Peek | Idle details | Every 25–60 seconds during automatic daytime rest. |
| Laptop doze | Idle details | One second without keys after at least 20 seconds of typing. 45-second cooldown. |
| Glitch | Idle details | Every 3–8 minutes while standing idle with no pointer nearby. A missed one is rescheduled. |

- Gestures reuse the existing 100 ms pointer sampling. They are measured from the middle of the sprite because the visor changes sides when he turns.
- Previews are under **Animations → Reactions**.
- Formatting, strict Clippy, 70 Rust tests, the release build, native self-test, restart, audio endpoint and the hard, soft and seated drops passed.
- **Not verified.** Gesture thresholds with a real mouse, 1× and 3× playback in the running app, mixed-DPI displays and idle CPU cost.

### Watching the pointer · v0.7.1

In v0.7.0 the visor moved but the idle loop kept bobbing him and closing his eyes, and idle decisions could walk him away.

| Stage | When | Behavior |
|---|---|---|
| Notice | Within 1.5 sprite widths | Interrupt the current idle action, hold the first idle pose and look at the pointer |
| Engage | After 250 ms | Turn, and play CURIOUS at most every 8 seconds |
| Watch | While it moves by 0.1 widths or more | No idle decisions or glitch. Blink every 4–8 seconds. Twitch an ear every 15–30 seconds with Idle details on. |
| Lose interest | Still for 15 seconds | Resume normal idle until it moves again |
| Let go | Beyond 2 widths | Keep looking for 1 second, then resume the loop from its first frame |

- Interrupted at once: walks, box, short naps (he stands up first), sneeze, reboot, random curious ears, the walk up to a window climb and the pause before a ledge hop. Only when he started them himself. Previews, held poses, Fetch, signals, music, typing, rest, pats and anything in the air or on a wall play on.
- Pointer movement is measured on the screen, so his own walking and turning do not count.
- Ear twitches keep the gaze by combining the two existing clips in memory. No artwork changed.
- On a window he stops walking and holds decisions. Looking from a window came in v0.8.0.
- Annoyed, he turns away and keeps his normal loop. A held Idle pose also keeps its loop.
- Timings and the movement threshold still need playtesting with a real pointer. The ledge behavior is only tested with a simulated perch.

### Window jumps after a hard landing · v0.7.1

A hard landing stops automatic window jumps and side climbs for 30 minutes. Another hard landing restarts the wait. Manual perching, dragging, ledge walks and hopping down still work. It follows **Hard landing reactions** and is kept in memory only.

### Dizzy flop loop · v0.7.1

SIT_D froze on its last frame after 0.3 seconds of stars. It now repeats an 800 ms lap of sixteen 50 ms steps until he gets up, for hard landings, double-clicks and the held pose. The user chose this version ("A quick") from a preview of three.

The app builds the sixteen frames in memory from SIT_D pixels. Two stars circle his head on an oval, the swirl eye turns a quarter every 100 ms, and he nods between the bodies of SIT_D frames 4 and 5 (counted from 0). The impact dust is left out. No artwork changed.

He stays down 1,800 ms after a hard landing (was 1,600) and 2,100 ms after a double-click (was 2,200), so STAND_D continues the orbit. Change either only in steps of 800 ms.

### Wide surprised eye · v0.7.2

The round surprised eye is now his normal slanted eye opened wide, chosen by the user from a set of mockups. It replaces 68 frames in PICKUP, FALL, STARTLE, EDGE, AGENT_THINK and CURIOUS, plus one each in DUCK, DIZZY, LAPTOP_DOZE and EMBARRASSED. It is placed relative to the mouth, like the normal eye. EDGE looks two pixels forward and one down, CURIOUS one forward and one up. The other 431 frames, all tags and all timings are unchanged.

### Looking from a window · v0.8.0

Seated on a window, Kimmix now follows a close pointer with his eye. It uses the same distances, 15-second interest and one-second linger as standing.

| Tag | Aseprite | JSON | Frame durations | Playback |
|---|---:|---:|---|---|
| `PERCH_GAZE_LEFT` | 500–515 | 499–514 | 16 × 130 | Match the current PERCH frame |
| `PERCH_GAZE_RIGHT` | 516–531 | 515–530 | 16 × 130 | Match the current PERCH frame |
| `PERCH_GAZE_UP` | 532–547 | 531–546 | 16 × 130 | Match the current PERCH frame |
| `PERCH_GAZE_DOWN` | 548–563 | 547–562 | 16 × 130 | Match the current PERCH frame |

- Only the eye moves, by the same offsets as the standing gaze. The original 499 frames, timings and tags are unchanged. The master now has 563 frames in 49 tags.
- The seated loop keeps playing while he looks, so his tail, legs and blinks carry on. Standing, he still holds the first idle pose.
- He never turns around on a window, so he can look back at a pointer behind him for as long as it holds his interest.
- On a window, the gaze previews under **Animations → Reactions** play the seated clips.

### Nudging him up · v0.8.0

Rubbing the pointer back and forth over his lower body while he sits gets him up. No click is needed and no artwork was added.

- **Gesture.** Inside sprite pixels 14–58 across and 48–68 down, the pointer moves at least 6 pixels away and comes back at least 5, in any direction, without pausing for more than 450 ms. Passing straight across does nothing. Head pats use a separate area.
- **On a window** he walks along the ledge for 2.5 seconds, away from the pointer, then sits again. When the window ends too close on that side he goes the way with more room. It works with Roam off. With gravity off he stays seated, because he cannot walk on a window then.
- **On the desktop** he stands up from a nap.
- Held poses stay put. There is no standing-on-a-window clip, so getting up there uses the existing walk.
- The area and distances need playtesting with a real pointer.

### Seated petting, tail wag and ear twitch · v0.8.1

| Tag | Aseprite | JSON | Frame durations | Playback |
|---|---:|---:|---|---|
| `PERCH_WAG` | 564–571 | 563–570 | 8 × 90 | Once after PAT on a window, then PERCH |
| `PERCH_EAR_TWITCH` | 572–575 | 571–574 | 80, 60, 80, 100 | Once from the first PERCH pose, then PERCH |
| `PERCH_PAT` | 576–599 | 575–598 | 24 × 100 | Once, then PERCH_WAG or PERCH |

- **Petting.** On a window he used to play the standing clip, with his feet in the wrong place. The seated one keeps the face, blush and hearts of PAT, dips the head one pixel under the hand and swings the seated tail. Body and legs stay still.
- **Wag.** Built from the seated tail poses with the happy eyes of the standing wag. The legs stay still. It has the same conditions as the standing wag.
- **Twitch.** The standing twitch moved to the seated head. It waits for PERCH frame 0 or 8, which are the same pose, so his legs do not jump. It uses the standing delays, 45–90 seconds or 15–30 while he watches the pointer, and keeps his gaze by combining the clips in memory.
- All three end on the first seated pose, so the loop continues from its second frame. The wag and the twitch follow **Idle details**.
- The seated blink was dropped. The PERCH loop keeps playing on a window and already blinks.
- The original 563 frames, timings and tags are unchanged. The master now has 599 frames in 52 tags.

### Last seated reactions · v0.8.2

| Tag | Aseprite | JSON | Playback |
|---|---:|---:|---|
| `PERCH_EMBARRASSED` | 600–607 | 599–606 | Once after STAND_D from a hard landing on a window, then PERCH |
| `PERCH_DUCK` | 608–613 | 607–612 | Once, then PERCH |
| `PERCH_DIZZY` | 614–623 | 613–622 | Once, then PERCH |
| `PERCH_GLITCH` | 624–629 | 623–628 | Once from the first PERCH pose, then PERCH |

- Triggers, settings, cooldowns and frame timings match the standing versions. He still never turns or perks up his ears on a window.
- The faces and effects come from the standing clips. The hands, seat and legs stay still, and the chest squashes above them. The duck drops the head 8 pixels instead of 10.
- All four end on the first seated pose, so the loop continues from its second frame.
- The original 599 frames, timings and tags are unchanged. The master now has 629 frames in 56 tags.
- This completes the seated versions of the v0.7.0 reactions. PEEK and LAPTOP_DOZE belong to naps and typing, which keep their own poses.

### Window gone · v0.8.3

| Tag | Aseprite | JSON | Playback |
|---|---:|---:|---|
| `PERCH_COYOTE` | 630–642 | 629–641 | 250, 110, 110, 90, 420, 80, 160, 80, 260, 80, 300, 70, 90. Once when his window goes away, then FALL |

- He sits on, swings his feet, tips his head to look down, looks back up with a sweat drop, and drops body first.
- The hands and seat stay still for the first eleven frames. In the last two the app moves him down by 3 and then 7 sprite pixels while the head rises as far in the artwork, so the head stays put and the neck stretches.
- The head tilt shifts the columns of the existing head. The eyes come from the gaze, duck and embarrassed clips, and the neck color from STARTLE.
- If the window comes back before the drop he returns to PERCH. Asleep, landing, walking or at the edge he falls at once.
- The original 629 frames, timings and tags are unchanged. The master now has 642 frames in 57 tags.

### Balancing on a moving window · v0.9.0

| Tag | Aseprite | JSON | Frame durations | Playback |
|---|---:|---:|---|---|
| `PERCH_LEAN_BACK` | 643–647 | 642–646 | 70, 4 × 110 | Loop from the second frame while the window moves the way he faces |
| `PERCH_LEAN_FORWARD` | 648–652 | 647–651 | 70, 4 × 110 | The same for the other way |
| `PERCH_WOBBLE` | 653–658 | 652–657 | 6 × 70 | Loop while the window is shaken or dragged fast |
| `PERCH_SLIP_BACK` | 659–662 | 658–661 | 70, 90, 130, 80 | Once, then FALL |
| `PERCH_SLIP_FORWARD` | 663–666 | 662–665 | 70, 90, 130, 80 | Once, then FALL |

- He reacts only while the window is in a move loop started by the user, with an unchanged size. Resizing, snapping, maximizing and programs moving windows do not count.
- Speeds are measured over about 90 ms, in pixels a second at 100% scaling. He leans from 150 and lets go below 60. He wobbles from 2,200, or after three turns of at least 25 pixels within 1.2 seconds. He slips at 5,500 over at least 50 ms and 250 pixels, sideways or downward. The constants are at the top of `src/physics/balance.rs`.
- The chest shears over the planted hands, the head tilts by shifting its columns, and the tail follows. The eyes come from existing clips.
- After a lean he passes through its first frame and then blinks in the seated loop.
- Asleep, held, petted or busy he rides along as before. With gravity off he never slips.
- The original 642 frames, timings and tags are unchanged. The master now has 666 frames in 62 tags.
- **Not verified.** The speeds need playtesting with a real mouse.

Additional toys and window interactions remain outside this scope.

### Shorter menu and Quiet mode · v0.10.0

His behaviors are meant to be discovered, so the menu no longer lists them. It keeps actions and the settings that affect the user's PC or work.

- **Always on:** roaming, resting, pointer awareness, idle details, mood, balancing, throwing, bounce, hard landings, window landings, window jumps, window climbing, beat sync, the DJ level meter and signals. Window climbing was off by default before. Old saved values are ignored.
- **Still a choice:** size, music response, gravity and its strength, Laptop while typing, Always on top, Hide during fullscreen, Start with Windows and Connect coding agents.
- **Animations** appears only when Shift is held as the menu opens, so the clips are not given away.
- **Stop holding** replaces Automatic and appears only while a pose is held.
- **Quiet mode** lasts 30 minutes, an hour or until turned off. He starts nothing himself except falling asleep, and ignores the pointer, music, typing and signals. Clicks, pats, nudges, throws and window physics still work. Only the open-ended choice is saved.
- **Menu color** (v0.10.1) is dark unless the Windows app mode is light, checked each time the menu opens. It uses undocumented uxtheme calls and stays light if they are missing.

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

**Later** — Corner peek, underside hang and monitor-edge slide. Balancing on a moving window and the startled slip shipped in v0.9.0. Reuse the same attachment checks. Moving-window reactions must never change the real window's position.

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
