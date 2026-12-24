# What's new

## 0.22.0

AI assistants can build scenes for you, a Formula effect to write patterns of your own, and three new sets.

- **AI assistants**, a new extension, off unless you switch it on. Claude Desktop, Claude Code, LM Studio with a
  model on your own computer, or any other program that speaks MCP can work on your show: lay out lights, make
  scenes and whole sets, write new patterns, and play them when you ask. Settings, Extensions has what to copy
  into the program you use.
  - It can test its work. A preview plays a scene off to the side, without touching your lights, and gives it a
    picture and a list of problems: a light left dark, nothing moving, too much white, flashing over the limit.
    It can check a formula, and every scene in the show.
  - Each change is one step of undo. It can only take back its own changes, never yours.
  - It cannot change the flash limit, files, songs or settings, and is not told your lights' addresses.
- **Formula**, a new effect, under "Write your own": one formula for the colour of each LED and one for how
  bright it is, such as `wave(x * 2 - beat)` or `y > 1 - bass`. The lights follow as you type, what is wrong is
  said under the box, and the (?) lists what a formula can use.
- **Three new sets** of six scenes in time with the beat, in the scene manager under Add a scene: **In time**;
  **Sway**, for slower songs; and **Left, right, centre**, for several lights taking turns.
- Side to side set to Lights, with only one light, swaps its halves instead of blinking all of it.

## 0.21.0

Five effects that keep time, each at a rate tied to the tempo.

- **In time with the beat**, a new section of effects. Each has **Rate, × the tempo**: 4×, 2×, 1×, ½×, ¼× or
  ⅛×, from four times a beat to once every eight beats. With a tempo found or tapped, each cycle starts on
  the beat; with none, they keep time as if at 120 beats a minute.
  - **Sine wave**: a smooth wave of light rolling right, left, out from the middle or in to it, one wave a
    cycle. On a matrix it can be drawn as a line. How many waves fit across can be set.
  - **Side to side**: two parts lit in turn, one each cycle: left and right, the sides and the middle, top
    and bottom, opposite corners, or every other light. Each part has its own colour; "Fade between" softens
    the change.
  - **Swell**: everything swelling and fading together, brightest on the beat.
  - **Fill up**: light filling from the left, the right, the middle or the sides, then draining away.
  - **Colour step**: every light changing to the next colour, two to twelve colours in turn.
- All but Sine wave light or darken a large part at once, so under the show's flash limit they halve their rate
  until they are within it, still on the beat, and say so in their settings.

## 0.20.0

Extensions you can switch off, a WLED light's page one click away, and NewSimple, a new layout to try.

- **Extensions**, a new page in Settings: optional parts of darkRGB, each with a switch, to turn off one that
  causes trouble on your computer. Off, it stops working in the background as well as leaving the screen:
  - Find WLED lights: the search on the network stops.
  - MIDI controllers: darkRGB lets go of them and leaves MIDI alone.
  - OpenRGB and USB strips: those lights stay in the show but are sent nothing, and their connections and
    ports are closed. Adding them is hidden.
  - Tailscale: darkRGB stops listening on the Tailscale address.
  - Beat This!: darkRGB's own beat finder reads the songs.
  - Tempo lookup: nothing is sent to GetSongBPM.
  - WLED page windows: a light's page opens in your browser instead.
  - Test patterns: hidden, and any showing stops.

  Each is on until switched off. The choice is kept on this computer, and only this computer can change it.
- **A globe on each WLED light** in the Lights panel opens its own WLED page in your browser in one click, with
  no address to type. In the desktop app it opens in your computer's browser; "In a window" in the light's
  settings still opens it in a darkRGB window.
- **NewSimple** (Beta), a third choice of layout in Settings, General, off unless you choose it. Five places,
  Scenes, Pads, Effects, Lights and Music, in a rail on the left or tabs at the bottom of a phone. Big type and
  big buttons; explanations wait behind an (i). Scenes are tiles in their colours, beside the brightness, the
  tempo with Tap, and Autopilot. Pads has the Live view's pads, faders and Customize. Effects shows each
  effect's main settings, with "All settings" for the rest.
  Lights are cards with their state, the globe and a switch; a tap opens everything about the light. Settings
  in NewSimple also keeps its explanations behind an (i). Nothing in a show changes by switching.

## 0.19.0

A light's number of LEDs can be changed after it is added, and darkRGB works over Tailscale.

- **LEDs**, in each light's settings in the Lights panel: type how many it has, or a matrix's columns and
  rows. It stays where it is on the stage and keeps what plays on it. On a light cut into zones, LEDs added
  or taken off come at the end of its last zone. It can be undone.
- **Read from WLED**, under it for a WLED light, asks the device how many it has (and
  its matrix, if it is one), as after changing them on its WLED page.
- **Tailscale.** With "Other devices" on, darkRGB also opens on this computer's Tailscale address, so your
  phone or another computer on Tailscale can open it from anywhere, after giving the code as on the home
  network. Settings shows the address, marked "on Tailscale". Nothing to forward or open.

## 0.18.0

A WLED light's own page, from darkRGB.

- **WLED page**, a button in each WLED light's settings in the Lights panel, and on its right-click menu.
  It opens the light's own WLED page (its LED count, pins, Wi-Fi, power limit and the rest) without typing
  its address. In the desktop app it opens in a darkRGB window of its own; links there that lead anywhere
  else open in your browser. In a browser, or on a phone, it opens in a new tab.
- In the desktop app, links that lead out of darkRGB, such as to a release page, now open in your browser.
  Closing darkRGB's main window also closes any WLED windows left open.

## 0.17.1

A new logo, and a fix to the top bar.

- **The eclipse:** a dark disc in a ring of red, green and blue light, a third each, with a glow that
  blends from one to the next. It is now darkRGB's icon on the desktop and in the browser's tab, and the
  mark in the top bar, in place of the three dots. The larger icons have DARK across the disc.
- **The top bar** in windows from about 860 to 1250 pixels wide: Edit, Live and Timeline no longer cover the
  logo, the show's name and undo and redo. The brightness and the transport go to a second line instead.

## 0.17.0

Test patterns, for finding and wiring LEDs.

- **Test patterns** in the Lights panel, under the list of lights. Pick a light, or every light, and a
  pattern: one LED by its number (with − and +, and Walk to step it along), zebra stripes, colour blocks
  of red, green and blue (or red, yellow and blue) every 5 or any number, the middle, quarters (a matrix's
  four corners), the ends (first green, last red), count marks every 10, one colour, and a chase.
- They show at once, on the lights and on the stage, even while darkRGB is stopped, until you end them.
  The stage numbers the LEDs a pattern marks. A pattern has its own brightness; on one light, the others
  are dark, or play the show if you choose. Nothing about a test is saved in the show.
- On a phone they are on the Lights page.

## 0.16.0

darkRGB can now be opened from another computer, a phone or a tablet on the same network, it has Play,
Pause, Stop and Output in place of Blackout, and a layout made for phones.

- **Other devices.** Settings, General, "Other devices": one switch, off until you switch it on. It
  starts and stops at once, with no restart. The address to open, a six-digit code and a QR code are shown
  there; scanning the QR code with a phone opens darkRGB and enters the code by itself. A device that has
  given the code is remembered, also after a restart, and listed with when it was last seen; Forget (or
  Forget all) disconnects it at once. "On the network" shows in the top bar while it is on.
- **Play, Pause, Stop and Output.** darkRGB now starts stopped, so nothing lights up until Play. Stop darkens
  the lights and keeps a dimmed still of the show in the preview, to work on it in peace. Pause holds the
  picture. Output (the power button) sends the lights black while the preview plays on. Each has a pad and
  a key; Blackout and Freeze pads in older shows become Stop and Pause.
- **Disconnect.** A switch at the top of the Lights panel stops darkRGB sending anything at all, so the
  lights go back to whatever they show by themselves until you connect again.
- **On a phone.** A layout of its own: the show and Play, Pause, Stop and Output at the top; the scene
  playing, the brightness and Next always at the bottom; tabs for Live, Scene, Lights and Music (and
  Timeline in the full layout). Menus slide up from the bottom, and holding a finger on something opens
  its menu, on iPhones too. The stage there is a picture that scrolls with the page, and moves lights only
  after Arrange. Buttons are finger-sized and fields no longer make the page zoom.
- **Fixes.** Reopening darkRGB on the Timeline view no longer leaves a black screen. The scene playing is
  highlighted in the scenes bar again. A narrow window or a tablet no longer scrolls sideways or hides the
  scenes. On Windows, a Bluetooth speaker or headphones that will not open as "the default" are opened by
  name instead.
- **The logo's colours.** The three dots are now red, green and blue, in that order, in the app, its icon
  and the browser tab.

## 0.15.0

A song's tempo, when it is known, now settles the tempo darkRGB reads it at. Beat finders most often go
wrong by reading a song at half, double or two thirds of its speed; with the tempo known, the beats are
still found in the sound, at the right speed.

- **The file's own tempo.** Many song files carry their tempo in their tags (as DJ programs and some
  publishers write it). darkRGB reads it, with the title and artist, when the song is read. Nothing goes
  online for this.
- **Set it by hand.** Right-click a song in the player and choose **Tempo…** to type one in, or to forget
  it again. A tick after the tempo in the song list means one is known.
- **Look it up online, if you want.** With a free key of your own from GetSongBPM, **Look up online**
  in the same panel asks it for the song's tempo. Only when pressed, and only the key, the title and the
  artist are sent. The key stays on this computer and is never sent to a phone or other device. Not every
  song is known there.
- On the fifteen test songs, reading each with its known tempo raised the songs read at the right tempo
  from twelve to fourteen, and the beats found from 71% to 75% of the reference ones.

## 0.14.0

Songs darkRGB plays itself (from the player or the timeline) now run in a better mode.

- **A steady tempo.** The tempo is the song's own, not worked out from each beat gap, so it no longer
  wavers by a beat or two a minute. Where a song really speeds up or slows down, it follows.
- **The song's parts.** Each song is read for its parts: intro, verse, build, drop, breakdown and outro,
  cut at the phrase lines where the sound changes, with parts that come back (a chorus) known as the same.
  The player's bar shows them in colour, and the Live view's "The song right now" says which part is
  playing and how long until the next.
- **Changes on the bar.** A new part starts on its bar line, so autopilot changes scene right on it,
  instead of some seconds later once the change has been heard. How big a moment is is judged against the
  whole song, so the quiet parts and the drops of each song are told apart.
- **Beat This!, optional.** A second beat finder, a neural network that also finds where bars start.
  Choose it under "Find the beat with" in the player; it is fetched once (11 MB) and checked, and reading
  a song with it takes a few seconds. On the fifteen test songs it fixed the two whose tempo darkRGB's own
  finder reads at the wrong level (a fast song and a slow piano piece) and got two others wrong, so it is
  offered to try, not chosen for you.

## 0.13.1

- The music player is easier to find: the top bar's button now reads **Music**, in every view, and the
  Live view has a **Music** panel of its own with the songs and all the controls. Shows whose Live view
  was arranged by hand can add it under Customize, "Add a panel".
- The update button only ever takes the file made for the version it is updating to.

## 0.13.0

- **A music player.** The new button at the top opens it. Add songs from this computer (MP3, WAV, OGG,
  FLAC, M4A) and play them in darkRGB, with a list, shuffle, repeat, a volume and a bar to jump about.
  The top bar shows what is playing with play and next.
- **The lights hear the song itself.** Before a song plays, darkRGB reads all of it: its tempo, every beat
  and where its parts change. While it plays, the lights take their sound straight from the file at the
  place being played, instead of from what the speakers give back: no capture to set up, nothing else
  mixed in, and the beat exact from the first bar. On fifteen test songs the tempo of the whole song was
  right for twelve, and the beats matched the reference beats better than listening live. The timeline's
  song is heard the same way. A switch in the player goes back to the computer's sound.
- **Update button.** When a newer version is published, "Update to…" appears at the top. It downloads
  the version that suits how darkRGB was installed, checks it against the release's checksums, installs
  it and starts darkRGB again (on Windows, the setup program takes over). darkRGB looks for one when it
  starts and once a day; this can be switched off under Settings, About.
- What's new and release notes show bold text and links properly.

## 0.12.0

LedFx's own effects, calmer scenes that follow the music, and better listening. LedFx is free software
under the GPL-3.0, like darkRGB, so its effects could be brought over with credit; see Help, Credits.

Effects

- **23 effects and 13 gradients from LedFx**, translated from its Python: Energy, Scroll, Wavelength,
  Power, Rain, Bands, Blocks, Magnitude, Pitch Spectrum, Spectrum, Bar, Multicolor Bar, BPM Strobe,
  Strobe, Scan, Energy 2, Melt, Marching, Crawler, Block Reflections, Gradient, Fade and Rainbow. They
  come first in the list. Eleven of darkRGB's first effects, the busier ones, moved to **Older
  effects** at the end; shows that use them are unchanged.
- The effect list can be narrowed to what an effect **reacts to**: bass, mids, highs, the beat, hits,
  the tune, or nothing.
- **Pin** effects to keep them at the top, and **hide** the ones you never use.
- **Alternating flash**: colours repeating along the lights, A B A B or A B C, each colour's blocks
  flashing in turn, on the beat or at its own speed. Size the blocks by how many there are or by a
  percentage of the length.
- **Screen colours**: the colours on your screen, around its edges (for a strip behind a monitor),
  across it, one colour for the room, or the picture itself on a matrix. Share the screen from the
  effect's settings; the window, or darkRGB in any browser on the same computer, sends a small picture
  of it about fifteen times a second. Nothing is recorded.

Scenes

- **24 new scenes**, each a slow base with one thing locked to the music, in place of busy ones. The
  starter scenes of a room, a club and a blank show are drawn from them.
- **Sets for kinds of music**: House and techno, Rock, Hip-hop and R&B, Chill and lounge. Each brings
  six scenes that go together, two calm, two steady and two big, in a set of their own. Scene manager,
  Add a scene.
- **Kinds of scene of your own**, besides quiet, in between and big: Chorus, Build-up, whatever you
  like. Next can go to the next scene of a kind, and a pad can too. Settings, Live and keys.

Sound

- The tempo is found more reliably: on fifteen real songs it is right 77% of the time, up from 65%
  (82% counting half or double time). Songs with a steady beat are mostly right 88 to 100% of the time.
- **New song** tells darkRGB the song has changed, so it listens afresh instead of carrying the last
  song's tempo over.
- **Lock** holds the tempo where it is, or at one you type, until you let it go.

Working with it

- **Light by light**: each light as a card with its own picture and its effects, like LedFx's devices
  page. An effect can be added for one light alone.
- **Right-click** a light, an effect, a scene, a pad or a light on the stage for what can be done with it.
- The pad editor opens just below its pad instead of at the top of the screen, and Escape closes it.
- **Drag** pads onto each other or into groups, and panels by their headings, in the Live view.
- The Timeline says plainly where to put a song, and takes a file dropped on it.

Lights

- **Strips on a USB cable**: an Arduino, an ESP or a WLED board running a sketch that takes the Adalight
  protocol. Pick the port, the number of LEDs and the speed. Checked against a stand-in port; it has
  not met a real strip yet.

## 0.11.0

Closing the gap with LedFx, and more ways to play a show live. What was taken from LedFx, what was changed
on the way and what was left out is listed in [docs/research.md](docs/research.md).

Scenes and playing live

- **Next.** A Next button, with Previous, in the scenes bar and in the Live view. It can go to the next
  scene in the list, to the next of the same kind, or to one that suits the part of the song playing
  right now. The small arrow beside it chooses, and can jump straight to the next scene for quiet,
  in-between or big parts.
- What a scene suits is set in its menu: **Any part**, **Quiet parts**, **In between** (new) or **Big
  parts**. Autopilot goes by the same.
- **Discard.** A scene changed without playing it can be put back as it was when you opened it.
- Number keys can play the scenes of the set in use by their place (key 1 the first, key 2 the second)
  instead of each scene keeping a key of its own. Settings, Live and keys; offered once you have sets.
- Seven ways for one scene to give way to the next: a fade, brighten, through black, through white, a
  wipe across the stage, an iris from its middle, and a dissolve. Settings, Live and keys, once scene
  changes fade.
- The Live view is made of panels. Under **Customize** each can be moved earlier or later or hidden,
  and hidden ones added back. New panels: **Next scene**, and **The song right now** (tempo, how big this
  part is, and the note). The faders and switches are a panel too.
- Pads can be put in named groups: pick a pad under Customize and type a group's name.

Effects

- Nine new effects. **Take turns**: halves of a light, or whole lights, flashing one after another.
  **Stage beams**: beams that sway, cross and fan like moving heads. **Note colours**: the colour follows
  the tune. **Waterfall**: the sound's low to high notes falling down a matrix. **Glitch**, **Lava lamp**,
  **Code rain**, **Life**, and **Moving picture**.
- **Moving picture** plays a GIF or a piece of video on a matrix, at its own speed or one showing to so
  many beats. Choose the file where the effect's settings are. Video is read by the page itself, so any
  file your browser plays will do; up to the first minute is kept, without sound.
- darkRGB now hears the note that stands out in the music. Any slider can follow it ("The note being
  played"), so any effect's hue can follow the tune.
- **Blur** softens any effect (full layout).

Lights

- Zones can be cut by percent as well as by numbers of LEDs, with an "Ends and middle" shortcut.
- A matrix's wiring can be set up in WLED or here. A matrix that WLED reports is left to WLED; choose
  "Here, in darkRGB" to describe it yourself and keep WLED as one plain strip.
- A computer's own lights: keyboards, memory, fans and the like, through the free OpenRGB program. In the
  Lights panel choose **Add a computer's own lights (OpenRGB)**. Written from OpenRGB's published
  protocol and checked against a stand-in for it; it has not met OpenRGB itself yet.

## 0.10.0

More ways to say what your lights are and how a pattern lies on them. Several came from a comparison with
LedFx; see [docs/research.md](docs/research.md).

- Zones. A strip can be cut into parts that are lights of their own, so the ends can play one effect and
  the middle another, each listening to a different part of the sound. Open the strip in the Lights panel
  and choose **Cut into zones**; **Make it one strip again** undoes it. The LEDs stay where they were on
  the stage, and whatever played on the strip plays on all its zones.
- A strip snaked into a matrix. Open the strip and choose **It is snaked into a matrix**, then say how
  many LEDs are in a row.
- Matrix wiring. Say which corner the first LED is in, whether the LEDs run along the rows or up and down
  the columns, and whether they snake. A small drawing shows the order.
- Three ways to lay an effect on several lights (full layout): **Across the stage**, by where the lights
  are; **On each light**; or **End to end**, one line through every LED in the order they are wired.
- **Blocks**: a pattern made of a few blocks, so several LEDs act as one. **Slide along**: move a pattern
  along its lights. Both in the full layout, for any effect.
- A folder can give all its effects the same part of the sound: "Everything inside listens to".
- A matrix made from a strip is put below the other lights, not on top of them.

## 0.9.0

Easier to find your way round: scenes you can see and manage, effects you can browse, lights you can plan
before they exist, and help built in.

- Help. The **?** at the top opens a quick start and a guide to each part of darkRGB, with a search box.
- Plan your lights before the hardware exists. Add virtual strips and matrices (now in the simple layout
  too), lay them out, group them and build scenes. When the real thing is up, open the light and choose
  **Connect to real hardware**: it keeps its place, shape, group, name and everything that plays on it.
  A single strip takes the number of LEDs the device really has.
- Effects are chosen from tiles, each with a small moving picture of the effect. Point at one, or press
  its ⓘ, to see it larger and read what it does. Sections fold, show six until asked for all, and there
  is a search box.
- The right panel now says which scene it holds: playing, changed since it was saved, or not a scene yet.
  **Save changes** and **Save as a new scene** are there.
- Change a scene without playing it. The scene opens in the panel and on the stage while your lights go on
  with what they were playing. **Done** keeps the changes; **Put it on the lights** plays it.
- A scene manager (**Manage scenes**, bottom left): every scene in the show, ten new ready-made scenes
  (twenty-five in all) to add one at a time, looks you kept from other shows, and new empty scenes.
- Sets of scenes. File scenes in named sets, such as Dinner and Party, and choose the set in use. The
  scene buttons, the next and previous keys and autopilot keep to it.
- The list of effects can be shown **By lights**: under the lights and groups each effect plays on.
- Groups of lights are easier to make: a labelled **New group** button in both layouts, and "Name these as
  a group" when an effect plays on several single lights.
- Folders of effects are easier to find: a labelled **New folder** button in both layouts. A folder can
  now point everything in it at the same lights in one go.
- Things close where they opened. The button that opens a list or a form stays where it is and closes it
  again, and the heading of an open effect or light stays in view while its settings scroll.
- "Lights lead the beat" is off unless you set it, and its text says what it can and cannot move: only
  things timed to the beat, never a reaction to a sound.
- Fixed: starting a live show opened its Live folder's settings by itself.

## 0.8.0

A beat that holds, tools that work on any pattern, and outputs that look after the hardware.

- The beat keeps going. When the drums drop out for a breakdown the tempo is held from memory, for up to
  sixteen bars, and picked up again when they return. The pause before a drop is counted through.
- Bars have a first beat. Four boxes in the Live view show where the bar is; press **Beat 1** on the first
  beat of a bar and scene changes and autopilot follow it.
- Corrections that keep the music's tempo: half time and double time, a nudge earlier or later, and tapping,
  which now adjusts the music's own beat when your taps agree with it. **Follow the music** undoes them all.
- Lights fire a little early, 50 ms by default, so they land with the sound and not after it. The setting
  is "Lights lead the beat" in Settings.
- MIDI clock: a DJ mixer or a music program that sends clock can drive the beat exactly.
- Any pattern can be mirrored, repeated, wrapped round its middle as a kaleidoscope, staggered from one
  light to the next, and have its colours turned round the colour wheel. The colour shift can follow the
  music.
- The angle of a pattern moves in steps of 45° in the simple layout, with two buttons that turn it an
  eighth of a turn either way. The full layout keeps the fine slider.
- Links have smoothing, and three more things to follow, all in time with the music: a climb, on and off,
  and a new level by chance.
- Beat pulse and Sweep can take their timing from the tempo.
- A power limit for each device, in amps. When a picture would draw more, the whole frame is dimmed alike.
  The device's settings show what the lights are drawing now. It is an estimate for 5 volt strips.
- sACN and Art-Net controllers can be told the order their colours go in.
- A delay for each device, to line a quick one up with a slow one.
- Smoother dim levels, as a switch on each device: slow fades near black move in finer steps. Off unless you
  switch it on, because it has not been seen on real LEDs yet.
- Closing darkRGB leaves the lights dark, and tells sACN controllers the stream has ended. Before, a pixel
  controller held its last frame.
- If the part that draws the frames ever fails, it starts again by itself and says so.
- Live shows no longer dim quiet parts of a song by default.
- Fixed: a short silence inside a song made the next loud part read as nothing special.
- Fixed: a full panel could squeeze its contents over each other.
- Fixed: Fit left the lowest light under the stage's buttons.

## 0.7.0

A timeline, shapes of your own, patterns that turn, and eight more effects.

- A timeline, in a third view beside Edit and Live. Choose a song; its outline is drawn and its tempo guessed
  for a beat grid. Click the Scenes lane to say which scene starts where. Drag in a pad's lane to hold that
  pad there: a flash, a strobe, a colour, a blackout. Clips move, stretch, snap to the beat and delete.
- Record a performance: press Record and Play, then choose scenes and press pads as the song runs. Everything
  is written onto the timeline to tidy up afterwards. Play and Record are in the Live view too.
- A timeline can repeat, for a show left running.
- Strips can be bent into shapes. Pick an arch, circle, square, triangle, star, zigzag or spiral, or draw
  your own corner by corner. Select a strip and choose Shape.
- Patterns can be turned: every effect has an Angle, and in the full layout a Spin. The angle can follow the
  music or a fader.
- A matrix hung at an angle, such as a square mounted as a diamond, now keeps its pattern the right way up.
  Turn the matrix on the stage to match how it hangs. (A switch puts back the old behaviour, where the
  pattern turned with the light.)
- Eight new effects, thirty in all: Scanner, Marquee, Breathe, Pinwheel, Peaks (bars with caps that hang
  and fall), Fireworks, Rings and Tiles. Most can keep time with the music.
- Fixed: lights flickered while being dragged on the stage.
- Fixed: a jump on the timeline while stopped did not show until playback started.

## 0.6.0

Controllers, a phone as a remote, words and pictures, more kinds of lights, and installers.

- The kinds of show are now called Light show, Live show, Room show and Blank.
- MIDI controllers. Any pad can learn a note: choose "MIDI" on the pad and press the key or pad on your
  controller. Knobs and faders can drive brightness, speed, sensitivity and the four live faders. Not yet
  tried with a real controller; please report how yours behaves.
- Undo and redo for every change to a show, with Ctrl+Z and Ctrl+Shift+Z or the arrows by the show's name.
  Dragging a slider is one step.
- Colour pads: one press recolours everything that is playing, and another gives the colours back.
- Pads can be spread over four pages, so one key or one controller pad can do four things. An XY pad bends
  two settings at once with one finger.
- Words: a line of text across a matrix, still or scrolling.
- Picture: any image, shrunk to fit your matrix. Simple pictures with strong colours look best.
- A show can keep hours, such as on at five in the afternoon and off at half past ten.
- Pixel controllers that take sACN (E1.31) or Art-Net can be added by address and universe, beside WLED
  devices. Not yet tried with a real controller.
- A phone or tablet as a remote: switch it on in Settings, open the address shown on the phone, and enter
  the six-digit code. Before, opening the app to the network let anyone on it control the lights.
- Installers: a setup program for Windows, a `.deb` and an AppImage for Linux. Every download now carries
  the licences of the libraries built into it.
- Fixed: answers to some commands never reached the part of the app waiting for them, so "Use" on a kept
  effect gave no confirmation.

## 0.5.0

A show for every kind of place, a simpler screen to start on, and sliders that move with the music.

- Starting a show asks what you are lighting: a room, a light show for a house or garden, or a club night.
  Each begins with scenes, pads and settings of its own. Or start blank.
- Eight new starter scenes, fifteen in all: Aurora, Fairy lights, Candy cane, Snowfall, Red and green, Warm
  glow, Colour hits and Storm.
- Five new effects: Stripes, Twinkle, Snow, Colour steps and Lightning. Six new palettes.
- The flash limit now belongs to each show. The first time something in a show flashes fast, you are asked
  whether to keep the limit or switch it off; after that a small note on the stage is all there is. A club
  show starts with it off.
- With the limit on, a strobe slows itself to three clean flashes a second instead of being softened, and
  stays in time with the music. Lightning, which only works flashing fast, is switched off and says so.
- A simple layout and a full one. Simple, which you start in, shows what most shows need. Full adds folders,
  groups, what an effect hears, how effects mix, keys on everything and every setting. One switch, in
  Settings or above the effects.
- Any slider can follow the music: loudness, bass, mids, highs, the beat, hits or the song's energy. Or a slow
  wave in time with the music, or one of four faders in the Live view.
- Palettes of your own: two to eight colours, picked in the colours list.
- Keep an effect with its settings, a whole look, or a palette, and use it in any show. Kept things are
  offered first when you add an effect, and listed under the show's name.
- When the music stops, the lights can change to a scene you choose and come back when it starts again.
- Autopilot picks calm scenes for the quiet parts of a song and big ones for the drops. Each scene can say
  which it is.
- An effect can be kept to strips or to matrices, whichever lights the show has now or gets later.

## 0.4.0

Live mode you can set up as you play, lights that follow the shape of the song, and a place for your shows.

- Flash limit: hard flashes faster than three a second are softened into a swell, on the lights and in the
  preview alike. One switch in Settings or the Live view turns it off, and a strict level is there for more
  care.
- Pads in the Live view can be set up without leaving it: Customize, click a pad, press a key. A pad no
  longer needs a key, so a touch screen can have pads of its own.
- "Fire it": a third thing a key can do. Each press sets off the effect's reaction as if a beat had hit, music
  or not. An effect can also be told to react only when fired.
- Hold a scene's key to show that scene only while it is held. New keys: next scene, previous scene, freeze
  the picture.
- Ready-made pads: a white flash, a strobe or a colour pulse in one click. They live in a pinned folder that
  stays put when the scene changes.
- Speed and sound sensitivity as faders in the Live view.
- Pick lights on the stage: click, Shift and click, drag a box, double-click for a whole group. Several lights
  move and turn together, and an angle can be typed.
- The lights follow the shape of the song: quiet parts are dimmer and calmer, drops hit harder. "Follow the
  song's energy" in Settings sets how much.
- Autopilot changes scene every few bars, and at once when the song changes. A scene can be told to sit out.
- Seven starter scenes in one click. "Try it with demo lights" adds them and starts autopilot.
- Five new effects: Strobe, Sweep, Chase, Fire and Meteors. Strobe and Chase can lock to the tempo.
- "Each light on its own": an effect drawn once per light instead of once across all of them.
- Shows: the show's name opens a list of your shows. Open, start new, copy, rename, delete (to a trash
  folder), or bring one in from a file. Nothing is replaced when you start or open another.
- 120 frames a second, with a note on what each of your lights can keep up with.

## 0.3.0

Playing the lights from the keyboard, and keeping a growing show tidy.

- Keys: give a scene, an effect, a folder of effects or a group of lights a key by pressing it. A key can
  switch its thing on each press, or only while it is held down, which is how to flash.
- The first ten scenes get the number keys by themselves.
- A Live view: a big stage with a pad for every scene and every key. Pads work by mouse and touch too.
- Scene changes can wait for the beat, and can fade instead of cutting.
- Tap the tempo when the music's beat is not being found, and fire a beat by hand.
- Folders for effects: drag effects in, fold the folder shut, switch or dim everything inside at once.
- Groups of lights: an effect can play on a whole group, and a group can be dimmed or switched off as one.
- Settings, behind the gear button: a brightness ceiling, frames per second, a delay for speakers that play
  late, the keys, and the show file.
- Save a copy of the show, open a show file, or start a new show and keep your lights.
- Scenes can be renamed and updated from their own menu.

## 0.2.0

New name: darkRGB.

- Opens as one app window. No browser tab, no terminal.
- Demo lights: switch on two strips and a matrix that exist only on screen, to try effects without hardware.
- Virtual lights: add strips and matrices of any size to plan a layout before wiring anything.
- Adding a device is quicker: the address field starts with your network's prefix, and "Scan" asks every
  address on that network for WLED devices when automatic discovery finds nothing.
- Effects collapse to one row each. Drag to reorder, rename and duplicate them.
- Each effect can react to everything, bass, mids, highs, or a frequency range you pick on a live spectrum.
- Any effect's brightness can follow the sound, including effects that otherwise ignore it.
- An Advanced switch reveals the less common settings; they stay out of the way until then.
- Effects respond more: steady sound reads low and hits stand out.

## 0.1.0

First working slice: lights that follow the music.

- Finds WLED devices on your network and adds them in one click, or by IP address.
- Captures whatever the computer is playing with no audio setup.
- Ten effects with live controls, stackable in layers.
- A live preview where you arrange strips and matrices by dragging.
- Scenes to save and recall a look.
- Master brightness and blackout.
