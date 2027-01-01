# Kimmix Desktop Pet roadmap

Kimmix lives inside the PC. Let people discover that through small surprises, playful gestures and reactions to everyday events. Keep care optional, with no hunger meter, daily chores or penalties for time away.

Checked entries are implemented in the local build. The [companion plan](COMPANION_PLAN.md) tracks existing behaviors and their implementation history.

## Five ideas to try first

The order is provisional. Effort estimates include sprite work and still need a technical review.

| Priority | Feature | Rough effort |
| --- | --- | --- |
| 1 | Visor screensavers | Low |
| 2 | Nose boop and standing paw high-five | Low–medium |
| 3 | Cursor stealing | Medium |
| 4 | RAM fishing | Medium |
| 5 | CPU overheating and cooling fans | Medium |

## Personality and interaction

- [x] **Nose boop** — Hover over his nose for 600 ms to make him recoil and wag his tail.
- [x] **Cursor stealing** — Kimmix pounces, grabs a pixel copy of the pointer and runs along the taskbar. When the real pointer moves, he looks from one to the other and quietly drops his copy. The real pointer stays visible and usable throughout.
- [x] **Hide and seek** — He hides behind a window, with just his ears giving him away. Hover over the ears to find him.
- [x] **Paw high-five** — While Kimmix is standing, hold the pointer above his head for 800 ms. He hops up to tap it. Seated Kimmix keeps his normal gaze behavior and never triggers a high-five.
- [x] **Dream bubbles** — While asleep, he dreams of RAM, food, music or chasing his ball.
- [x] **Visor cleaning** — He wipes his visor after three nose boops.
- [x] **Ear adjustment** — He sometimes straightens his ears after a hard landing.
- [x] **Phantom itch** — He crouches and scratches his ear with a hind paw on the floor.
- [x] **Print Screen** — He poses after the key is released, with a separate opt-out.
- [ ] **Tail grooming** — He brushes his tail.
- [x] **Fake death** — After a spectacular throw, his visor shows `X_X`. One eye opens to check whether anyone is watching.
- [ ] **Favorite spot** — He learns where you often put him down and sometimes returns there on his own.

## Protogen reactions

- [ ] **Charging mode** — When the laptop plugs in, Kimmix connects his own tiny charging cable.
- [ ] **CPU overheating and cooling fans** — Sustained CPU activity spins up his miniature fans. They wind down when the workload eases.
- [ ] **Blue screen** — A rare pretend crash fills only his visor, followed by a reboot.
- [x] **USB detection** — He perks up when a USB device connects and looks puzzled when it disconnects.
- [ ] **Wi-Fi lost** — A disconnected icon appears on his visor as he searches for a signal.
- [ ] **Firmware update** — A tiny progress bar creeps across his visor during an idle animation.
- [ ] **Visor screensavers** — While he rests, show a bouncing DVD logo, falling pixels or a field of stars.
- [x] **RAM fishing** — He casts a line below the taskbar and reels in a stick of RAM or another stray computer part.

## Mini-games and toys

- [ ] **Angry Kimmix** — In a dedicated game, pull him back like a slingshot and launch him at temporary targets.
- [ ] **Keepy uppy** — Help him bounce a ball on his head for as many hits as possible.
- [ ] **Paper airplane** — He folds a plane and sends it gliding across monitors.
- [ ] **Bubble wrap** — He finds a sheet and enthusiastically pops every bubble.
- [ ] **Desktop fishing** — Cast from the screen edge to collect pixel fish. Reuse the RAM fishing animation.
- [ ] **Tug of war** — Grab one end of a rope while Kimmix pulls the other.
- [ ] **Snow globe** — Shake him to stir up a flurry of particles that slowly settles.

## Music and streaming

- [ ] **Air guitar** — He breaks out a solo during energetic music.
- [ ] **Glow sticks** — He waves a pair of lights in time with the beat.
- [ ] **Headphone mode** — He puts on headphones when the audio output changes to a headset.
- [ ] **Beat drop** — He crouches in anticipation and jumps as the beat lands.
- [ ] **Streamer mode** — Give OBS a dedicated transparent window to capture Kimmix.
- [ ] **Twitch interaction** — Let streamers opt into viewer commands for pats, snacks and throws, with cooldowns.
- [ ] **Chat emotes** — Show selected chat reactions on his visor.

## Developer companion

Build on the existing local [agent signals](README.md). Each proposed event gets a short visual cue.

| Event | Kimmix’s reaction |
| --- | --- |
| Tests running | Inspects the work through a magnifying glass. |
| All tests passed | Proudly holds up a green checkmark. |
| Compilation error | A tiny explosion leaves soot on his face. |
| Git commit | Packs and seals a cardboard box. |
| Git push | Sends the box into orbit on a rocket. |
| Merge conflict | Two mini Kimmixes tug on opposite ends of a cable. |
| Waiting for approval | Holds up a little sign and looks at you. |
| Long-running task | Sips coffee while watching a progress bar. |

## Long-term companionship

- [ ] **Welcome back** — He greets you when you unlock Windows.
- [ ] **Goodnight wave** — He waves during shutdown if time permits, without delaying Windows.
- [ ] **Birthday celebration** — He brings out a tiny cake on a chosen date.
- [ ] **Seasonal accessories** — Dress him up for Christmas, Halloween and Songkran.
- [ ] **Friendship milestones** — Unlock rare animations through ordinary play, with no streaks to maintain.
- [ ] **Photo album** — Collect sprite snapshots of rare behaviors as you discover them, without capturing the desktop.
- [ ] **Daily surprise** — He occasionally brings you a random pixel-art object when you return.
