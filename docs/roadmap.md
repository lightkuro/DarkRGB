# Roadmap

darkRGB aims at three ways of running lights in one program: following the music, playing them live, and
laying a show out against a song. It is built for room and desk setups (a few WLED devices, up to a few
thousand LEDs) and for house and yard shows (many controllers, 5,000 to 50,000 LEDs). The design is in
[architecture.md](architecture.md); what each version added is in the [changelog](../CHANGELOG.md).

## Where it stands

| Part | Works today | Still to come |
|---|---|---|
| Following the music | Sound from the computer with no setup, on Windows and Linux. Tempo, beats, bars, hits in bass, mids and highs, the song's energy and its sections. A built-in music player whose songs are read whole first: an exact beat and a steady tempo, bars, and the song's parts (intro, verse, build, drop, breakdown, outro), with Beat This! as an optional beat finder, and the song's tempo taken from its tags, typed in, or looked up online with GetSongBPM. 64 effects, 49 ready-made scenes and sets of six for kinds of music; autopilot. | Better beat and bar finding for hard songs (some sit on the off-beat; fast songs can be read at two thirds of their speed), song parts checked against annotated songs, and stems (drums, bass, vocals) to drive lights by. Open-source analysis is being looked at, built in or as an optional add-on. |
| Playing live | Pads and keys for scenes, effects, folders, groups and actions; hold, switch or fire; MIDI controllers; colour pads, four pages, an XY pad; tap tempo, nudge, half and double time, lock; a Live view you arrange; Play, Pause, Stop, Output and Disconnect; test patterns for wiring; other computers, phones and tablets on the same network, with a layout of its own on a phone. | A grid of clips that start from the top; MIDI feedback lights on controllers; a printable key map. |
| Timeline | A song with a lane for scenes and one for every pad; clips placed by hand or recorded by playing; snapping to the beat. | Curves on any setting; a preview at the playhead while stopped; copy and paste; markers; running a timeline with nobody there. |
| Lights | WLED (DDP), sACN and Art-Net controllers, a computer's own lights through OpenRGB, strips on a USB cable (Adalight). Zones, snaked matrices, bent strips, power and brightness limits, colour order, delays. | A calendar for a show's hours; xLights layout import; `.fseq` export for Falcon Player; DMX fixtures; Hue, Nanoleaf and other lamps; a 3D preview. |
| Getting it | Installers for Windows (setup program) and Linux (`.deb`, AppImage), plain programs for both, and an update button. | A signed Windows build (unsigned, Windows warns before the setup runs); Flatpak; macOS. |

## What has been tried, and what has not

| | Linux | Windows |
|---|---|---|
| Automated tests (about 410) | pass | pass |
| Sound from the computer, no setup | works on PulseAudio and PipeWire | works |
| The app window | works, keys and music player included | built by the project's checks; opened by few people so far |
| Beat finding on real music | measured on fifteen Creative Commons songs: tempo right for twelve when the song is read whole | the same code |
| Real WLED devices | tried over Wi-Fi (on Linux or Windows was not recorded); **not yet over Ethernet** | see Linux |
| sACN, Art-Net, OpenRGB, serial strips | checked against stand-ins written from each protocol; **no real ones yet** | the same code |
| MIDI controllers | message handling tested; no real controller yet | the same |
| Installers | the `.deb` and AppImage build; the update button swapped an AppImage in a test | the setup program builds; its update path is not yet tried |
| Screen colours | works in a browser; the Linux app window may not offer screen sharing | not yet tried |
| Other devices on the network | checked with a second address on the same computer and phone-sized browsers; a real phone over Wi-Fi not yet | the same code; the firewall question Windows asks not yet seen |

If you try darkRGB with real lights, the "Hardware report" issue template is the most useful thing you can
send.

## Known limits

- **Flashing.** The flash limit judges the whole picture, so one small light flashing fast among many
  steady ones is not held back. It is a safeguard, not a guarantee.
- **Power.** The power limit is an estimate for 5 volt strips at 60 mA a pixel: a help, not a fuse.
- **Network.** With other devices on, darkRGB listens on the local network, asks each new device for a
  code and speaks plain HTTP; see [SECURITY.md](../SECURITY.md).
- **Disconnect** stops sending. sACN receivers are not told the stream has ended, so some hold the last
  frame for a few seconds before they let go.
- **Songs** are not put inside shared or exported shows; a show names its song and each person uses
  their own copy.
- **Performance.** The engine has run 50,000 LEDs on ten simulated devices at 60 frames a second; real
  networks and the preview at that size are not measured.
