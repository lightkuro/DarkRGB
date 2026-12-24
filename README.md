# darkRGB

A modern, visual LED show controller for Windows and Linux. One app for three jobs that existing tools split
between them:

- **Audio-reactive:** lights follow whatever the computer is playing, with no audio routing setup.
- **Live:** trigger effects, colours and scenes from the keyboard, a touch screen, a phone or a MIDI controller,
  like a lighting console.
- **Timeline:** shows laid out in time against a song, placed by hand or recorded by performing them.

It sends to ESP32 controllers running [WLED](https://kno.wled.ge/), to pixel controllers that take sACN
(E1.31) or Art-Net, to a computer's own lights through OpenRGB, and to strips on a USB cable (Adalight).

![darkRGB: a room show on demo lights, in the simple layout](docs/images/main.png)

## Who it is for

Starting a show asks what you are lighting, and sets the show up to suit:

- **A room show**, for a desk, a shelf or a bedroom. Scenes that change by themselves with the music, a calm
  scene to wait in when the music stops, and nothing to learn first.
- **A light show** on a house, in a garden or in a window. Festive scenes (fairy lights, candy cane, snow,
  red and green), long and slow to change, gentle on people passing by. It can keep hours: on at dusk, off
  at bedtime.
- **A live show**, for a party, a dance floor or a stage. Pads to play the lights by hand: white flash,
  strobe, colour pulse, lightning, stop, tap tempo. Scene changes land on the beat.

Or start blank. The kind of show only decides what it begins with; everything can be changed afterwards.

## Status

Version 0.22.0. Audio-reactive mode and live control are both complete enough to run a show with:
sixty-seven ready-made scenes and seven sets of six, seventy effects (twenty-three of
them LedFx's own), pads, keys and MIDI controllers, autopilot, any slider tied to the music, and undo. The
timeline plays, records and edits, and has not yet been used for a whole show by anyone.

**Tried with real WLED lights over Wi-Fi, from Windows.** Linux with real lights, WLED over Ethernet, sACN and
Art-Net controllers, OpenRGB and strips on a USB cable have not been tried yet, only checked against stand-ins
written from each protocol.

Beat finding has been measured on real songs and is right for most; some songs still trip it (it can sit
on the off-beat, and a fast song can be read at two thirds of its speed), less so when the song's tempo
is known from its tags, typed in, or looked up. What has been tried on Linux and Windows, and what has not,
is in [docs/roadmap.md](docs/roadmap.md).

**Flashing lights.** Fast flashing can trigger seizures in people with photosensitive epilepsy. Each show has
a flash limit that holds flashing to three a second: strobes slow down to that, and anything else that
flashes faster is softened. A new show starts with it on, and asks you to choose the first time something
flashes fast; a live show starts with it off. With the limit off and other people in the room, that risk is
yours to manage. The limit judges the whole picture and is a safeguard, not a guarantee.

What works today:

- Help built in: the **?** at the top has a quick start and a guide to each part.
- Plan first, wire later: virtual lights are laid out, grouped and given scenes, then connected to real
  hardware one by one, keeping everything.
- Opens as one window. Finds WLED devices on the network, adds them by address, or scans the network for them.
  Pixel controllers that take sACN or Art-Net are added by address and universe.
- Demo lights and virtual lights that exist only on screen, for trying effects and planning layouts without
  hardware. One click on first run gives demo lights and a show that is already running.
- A simple layout by default, and a full one with every control, switched by one setting.
- Captures system audio with no setup and analyses it: loudness, 32 frequency bands, hits in bass, mids and
  highs, tempo and beats, how big this part of the song is, and when the song moves to a new section.
- A beat that holds: the tempo is kept from memory through a breakdown, bars have a first beat you can set,
  and half time, double time, a nudge and tapping correct it without letting go of the music. Lights fire a
  little early so they land with the sound. A mixer or music program that sends MIDI clock can drive it.
- Sixty-four effects in layers, twenty-three of them LedFx's own (Energy, Scroll, Power, Melt, Pitch
  Spectrum, Bar and more), among them words, small pictures and the colours on your screen. Many keep time
  with the music: a scanner crosses in a beat, tiles reshuffle on the beat, rings leave the middle one a
  beat, colours repeating along a strip flash in turn. The list can be narrowed to what an effect reacts
  to (bass, mids, highs, the beat), and effects can be pinned or hidden. Each can
  play on all lights, chosen ones, a group, or only strips or only matrices; drawn across them or once per
  light; reacting to everything, bass, mids, highs or a frequency range you pick.
- A pattern can be turned, in steps of 45° or to any angle, and set spinning, and the angle can follow the
  music. A matrix hung at an angle, such as a square mounted as a diamond, keeps its pattern the right way up.
- Any pattern can be mirrored, repeated, wrapped into a kaleidoscope, staggered from light to light, and
  have its colours turned round the colour wheel.
- Strips can be bent into shapes: arches, circles, stars, zigzags, outlines, or anything drawn corner by
  corner. A strip can be cut into zones that take their own effects, or said to be snaked into a matrix,
  with the wiring (first LED's corner, rows or columns, snaked or not) set and drawn.
- An effect on several lights is laid across the stage, on each light, or end to end through the LEDs in
  the order they are wired.
- A timeline: a song, a lane for scenes and a lane for every pad. Clips are placed by hand, snapping to the
  beat, or recorded by playing the show while the song runs.
- Any slider can follow the music (loudness, bass, mids, highs, the beat, hits, the song's energy), a shape
  in time with it (a slow wave, a climb, on and off, a new level by chance), or a fader in the Live view,
  with as much smoothing as you like.
- Colours from built-in palettes or palettes of your own.
- Quiet parts of a song are dimmer and calmer and drops hit harder; a setting says how much.
- Effects are chosen from tiles with a moving preview of each, in sections, with a search box.
- A scene manager: sixty-seven ready-made scenes, sets of six for kinds of music (house and techno, rock,
  hip-hop and R&B, chill and lounge) and in time with the beat (In time, Sway, and Left, right, centre), sets of scenes for different occasions, and changing a scene out of
  sight while the lights play another.
- Play, Pause, Stop and Output. darkRGB starts stopped: Stop darkens the lights and keeps a dimmed still of
  the show in the preview, Pause holds the picture, and Output sends the lights black while the preview plays
  on. Disconnect, in the Lights panel, stops sending anything, so the lights show their own.
- Scenes and master brightness. Autopilot changes scene every few bars and when the song changes,
  choosing calm scenes for quiet parts and big ones for drops. When the music stops, the lights can wait in a
  scene of your choosing.
- Next and Previous, going to the next scene in the list, the next of the same kind (quiet, in between,
  big, or kinds you name yourself), or one that suits the part of the song playing now. Seven ways for one scene to give way to the
  next: fade, brighten, through black or white, wipe, iris, dissolve.
- Pads and keys for scenes, effects, folders, groups, stop, pause, output, tap tempo, a hand-fired beat, next
  and previous scene. A press can switch its thing, act only while held, or fire the effect's reaction.
- A Live view made of panels you can move, hide and add, with all the pads, set up in place and usable by
  touch, and faders for speed, sensitivity and anything you link to them. Pads go in named groups and over
  four pages; colour pads recolour everything that is playing; an XY pad bends two settings with one finger.
- GIFs and pieces of video on a matrix, at their own speed or in time with the music.
- The lights in and around a computer (keyboards, memory, fans) through OpenRGB, and strips on a USB cable
  (Adalight), beside WLED, sACN and Art-Net.
- A light-by-light view, each light a card with its own picture and effects, and right-click menus on
  lights, effects, scenes and pads.
- New song and Lock for the beat: listen afresh when the song changes, or hold the tempo.
- A music player: songs kept and played in darkRGB, each read whole before it plays, so the lights hear the
  song itself with its exact beat rather than the speakers' sound.
- An update button that installs a newer published version and starts darkRGB again.
- MIDI controllers: any pad can learn a note, and knobs and faders can drive brightness, speed, sensitivity
  and the four faders.
- Test patterns to find and wire LEDs: one LED by its number, zebra stripes, colour blocks every few LEDs,
  the middle, quarters, the ends, count marks, one colour and a chase, on one light or all of them.
- A WLED light's own page, from a button in its settings: in a window of its own in the desktop app, or a
  new tab in a browser, without typing its address.
- A light's number of LEDs, or a matrix's columns and rows, can be changed after it is added, or read from
  the WLED device itself.
- AI assistants, off unless you switch them on: Claude, or a model running on your own computer, can make scenes,
  sets, patterns and light layouts for you through MCP, and test them before you see them. See
  [Using an AI assistant](#using-an-ai-assistant).
- Write your own pattern: the Formula effect takes one formula for colour and one for brightness.
- Another computer, a phone or a tablet on the same network, or on your Tailscale network, can open it,
  once switched on in Settings and after giving a six-digit code (or scanning a QR code) shown on the
  computer. Devices are remembered until
  forgotten. On a phone it has a layout of its own: tabs, a bar with the scene, the brightness and Next, and
  menus that open from the bottom.
- Undo and redo for every change to a show.
- Hours for a show to keep: lit from one time of day to another, dark in between.
- Care for the hardware: a power limit in amps for each device, a delay to line devices up, the colour order
  for sACN and Art-Net controllers, and lights left dark when darkRGB closes.
- A library: your shows (open, new, copy, rename, delete), and effects, looks and palettes you keep to use in
  any show. Every change saves itself.

![The Live view of a live show while the white flash pad is held](docs/images/live.png)

Starting a show, the question about flashing, and the fifteen starter scenes:

![Choosing what a new show is for](docs/images/new-show.png)

![The question a show asks the first time something flashes fast](docs/images/flash.png)

![The starter scenes for room shows, light shows and live shows](docs/images/looks.png)

The full layout, with a slider following the bass, and what has been kept for any show:

![The full layout: an effect's strength follows the bass](docs/images/full.png)

![Effects, looks and palettes kept in the library](docs/images/kept.png)

The timeline, with a song, scenes and pads on it:

![The timeline playing: a song's outline, scene clips and pad clips](docs/images/timeline.png)

A strip bent into an arch over a matrix hung as a diamond, and the shape editor:

![An arch of lights over a diamond-mounted matrix whose words stay level](docs/images/shapes.png)

![The shape editor with a star drawn from ten corners](docs/images/shape.png)

Choosing an effect: tiles with a moving picture of each, and the one pointed at described at the top:

![The effect picker: tiles in sections, with Ripple described and moving at the top](docs/images/picker.png)

The scene manager, with scenes filed in two sets, and the ready-made scenes to add:

![The scene manager listing a show's scenes, each filed in Dinner, Party or every set](docs/images/scene-manager.png)

![Ready-made scenes, each with a picture, a description and an Add button](docs/images/scene-presets.png)

Changing a scene out of sight: the panel and the stage show Kaleidoscope while the lights play Pulse:

![A scene being changed without being played, marked "not on the lights"](docs/images/blind.png)

A light planned on screen being connected to hardware, and the help window:

![A virtual strip's settings with the form that connects it to a WLED device](docs/images/connect.png)

![The help window open on the quick start](docs/images/help.png)

A shelf strip cut into three zones, the edges on the bass and the middle on the highs, and a strip snaked
into a 16 by 16 sign with its wiring drawn:

![A strip in three named zones with different effects on the edges and the middle](docs/images/zones.png)

![A matrix's wiring: a drawing of the LED order, snaked, first LED bottom left](docs/images/wiring.png)

New in 0.11.0. Next can keep to one kind of scene or follow the song; the Live view is made of panels you
arrange, with pads in groups of your own; a GIF or a piece of video plays on a matrix; and nine more
effects, among them lights that take turns and beams that sway like moving heads:

![The menu beside Next: in order, the same kind, or by the song](docs/images/next.png)

![The Live view being arranged: panels with move and hide buttons, and pads in a group called Flashes](docs/images/live-panels.png)

![A video playing on a matrix, chosen where the effect's settings are](docs/images/movie.png)

![Take turns, Stage beams, Note colours, Waterfall, Glitch, Lava lamp, Code rain and Life](docs/images/effects-0-11.png)

The beat in the Live view: four boxes for the bar, the tempo, and the corrections beside it:

![The Live view with the beat bar: 124 BPM, with the music](docs/images/beat.png)

Tools that work on any pattern, here a kaleidoscope of six wedges, and a controller's settings with a power
limit holding it to 4 amps:

![A kaleidoscope on a matrix, with the angle, mirror, repeat and colour shift controls](docs/images/pattern-tools.png)

![A pixel controller's settings: colour order, power limit, delay and smoother dim levels](docs/images/device.png)

The eight effects added in 0.7.0:

![Scanner, Marquee, Breathe, Peaks, Fireworks, Rings, Pinwheel and Tiles](docs/images/effects-new.png)

A picture on a matrix, and adding a pixel controller that is not WLED:

![A small picture chosen from a file, shown on the matrix](docs/images/picture.png)

![Adding an sACN or Art-Net controller by address and universe](docs/images/pixels.png)

## Try it

Download the newest version from the [Releases page](../../releases/latest):

| Your system | File |
|---|---|
| Windows 10 or 11 | `darkRGB_<version>_x64-setup.exe`, the setup program |
| Linux (Debian, Ubuntu, Mint and the like) | `darkRGB_<version>_amd64.deb` |
| Any other Linux | `darkRGB_<version>_amd64.AppImage`: make it runnable and open it |
| Either, without installing | the `-portable` zip or tar.gz, holding the two programs below |

`SHA256SUMS.txt` lists each file's checksum. Once installed, darkRGB tells you when a newer version is out
and updates itself when you press "Update to…" (Settings, About, has the same).

Builds between releases are attached to runs of the [CI workflow](../../actions/workflows/ci.yml) for a
week.

| Program | What it is |
|---|---|
| `darkrgb` | The app. Double-click it. On first run, choose "Try it with demo lights" if you have no hardware to hand. |
| `darkrgb-cli` | The same engine from a terminal. Opens the UI in your browser, and has the checks below. |

Windows will warn that the programs are unsigned. Every download carries `THIRD-PARTY-LICENSES.txt`, the
licences of the libraries built into it. The app window uses the system's web engine: WebView2 on
Windows (part of Windows 11, and installed with Edge on Windows 10) and WebKitGTK 4.1 on Linux
(`libwebkit2gtk-4.1-0`, present on most desktops). `darkrgb-cli` needs neither.

```
darkrgb-cli                start the engine and open the UI in a browser
darkrgb-cli --lan          also let other devices on your network open it, once they give the code it prints
darkrgb-cli audio-test     check that system audio is captured with no setup
darkrgb-cli ddp-test IP    stream a test pattern to one WLED device and report how steady it was
darkrgb-cli discover       list WLED devices found on the network
darkrgb-cli midi-test      list MIDI controllers and print what they send
darkrgb-cli --help         all options
```

### Checking your WLED lights

Run `darkrgb-cli ddp-test` followed by a WLED device's IP address. A white dot should glide along the lights
without stutter for 20 seconds, and the command prints how steady the stream was. darkRGB has
been tried with real lights from Windows over Wi-Fi, and not yet from Linux or over Ethernet, so reports are
still welcome: what it prints, your operating system, the WLED version, the LED count, and whether the device is
on WiFi or Ethernet.

## Using an AI assistant

darkRGB can be driven by any program that speaks MCP (the Model Context Protocol) on the same computer: Claude
Desktop, Claude Code, LM Studio with a local model, and others.

1. In darkRGB: Settings, Extensions, switch on **AI assistants**, and press Copy.
2. In Claude Desktop: Settings, Developer, Edit Config, and paste. In LM Studio: edit `mcp.json`, and paste. For
   Claude Code, choose its tab and run the line it shows. Restart the program.
3. Keep darkRGB open, and ask: "Look at my darkRGB lights and make a set of six scenes for a house party."

It can look at the show, lay out lights, make scenes and sets, write new patterns with the Formula effect, and
play them when you ask. It tests its own work: a preview plays a scene off to the side and gives it a picture and a
list of problems, such as a light left dark or flashing over the limit, without touching your lights. Everything it
changes can be undone, and it can only undo its own changes, not yours.

It cannot change the flash limit, your files, settings or songs, and it is not told your lights' addresses. What it
is told (the names of your lights, groups and scenes, and the previews) goes to the model you use; with a local model
it stays on your computer.

## Build from source

Needs [Rust](https://rustup.rs/) (the version in `rust-toolchain.toml` is installed for you) and
[Node.js](https://nodejs.org/) 22 with [pnpm](https://pnpm.io/). On Linux, MIDI needs `libasound2-dev` and the app window needs the rest:

```
sudo apt install libasound2-dev libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev librsvg2-dev libayatana-appindicator3-dev
```

```
cd ui && pnpm install && pnpm build && cd ..
cargo build --release -p darkrgb-desktop -p darkrgb-engine
./target/release/darkrgb
```

The UI is embedded in the programs, so build it first. `cargo test` runs the tests, including end-to-end tests
that drive a simulated device; it does not build the app window, so it needs none of the Linux packages above.

To work on the UI with live reload, run the engine and Vite side by side:

```
cargo run -p darkrgb-engine -- --no-open
cd ui && pnpm dev          # then open http://localhost:5173
```

`cargo run -p darkrgb-sim` starts pretend WLED devices that speak the real network protocol, for testing
discovery and streaming without hardware.

## Layout

```
crates/core      layout, layers, effects, renderer, flash limit (no I/O)
crates/audio     audio capture and analysis
crates/output    DDP, sACN, Art-Net, WLED info, discovery, network scan
crates/engine    the engine as a library (commands, live state, MIDI, pairing, library of shows), and darkrgb-cli
crates/desktop   darkrgb, the app window (Tauri)
crates/sim       a pretend WLED device for tests
ui/              the interface (React, TypeScript, Vite)
tools/           scripts for builds: list third-party licences, check the glibc Linux files need and the assistant's side
docs/            research, architecture, roadmap
```

- [CONTRIBUTING.md](CONTRIBUTING.md): how to build, test and send changes.
- [SECURITY.md](SECURITY.md): what the program exposes on a network, and how to report a problem.
- [docs/research.md](docs/research.md): what xLights, Vixen and LedFx do well, where they hurt, and the gap.
- [docs/architecture.md](docs/architecture.md): the stack and the core design.
- [docs/roadmap.md](docs/roadmap.md): where each part stands, what has been tried, what comes next.
- [CHANGELOG.md](CHANGELOG.md): what's new in each version.

## Credits

To [LedFx](https://github.com/LedFx/LedFx) (GPL-3.0), by Austin Hodges and the LedFx contributors. Since
0.12.0, twenty-three of its effects and thirteen of its gradients are here, translated from its Python into
Rust in `crates/core/src/ledfx_effects.rs`, whose header credits LedFx and lists what was changed. Before
that, darkRGB was measured against it: zones, the ways of laying an effect on lights, blocks, transitions
between scenes, blur, pitch to colour, the light-by-light view and the GIF player came from that
comparison; see [docs/research.md](docs/research.md).
To [WLED](https://kno.wled.ge), which most of the lights this was written for run, and to
[OpenRGB](https://openrgb.org), whose published protocol the computer-lights output follows.

Developed with Opus 5.5/5.6

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE). The effects translated from LedFx
(`crates/core/src/ledfx_effects.rs` and `ledfx_ripple.rs`) are under GPL-3.0, as LedFx is, so the program
as built is distributed under version 3 of the GPL.
