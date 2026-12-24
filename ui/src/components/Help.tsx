// The help window: a quick start, and how each part of darkRGB is used.
// Written as plain data so it can be searched.

import { CircleHelp, Search, X } from "lucide-react";
import { useEffect, useState, useSyncExternalStore } from "react";
import { Store } from "../engine";

/** The topic the help window is open on, or null when it is shut. */
export const helpTopic = new Store<string | null>(null);

type Block = string | { steps: string[] } | { list: string[] } | { head: string };

interface Topic {
  id: string;
  title: string;
  blocks: Block[];
}

const TOPICS: Topic[] = [
  {
    id: "start",
    title: "Quick start",
    blocks: [
      "Five minutes from nothing to lights that move with your music. You do not need any hardware to try it.",
      {
        steps: [
          "Start a show. On first run, choose what you are lighting: a room, a light show for a house or garden, or a live show. Each begins with scenes ready to play. \"Try it with demo lights\" gives you two strips and a matrix on screen.",
          "Play some music on this computer. darkRGB listens to whatever the computer is playing; there is nothing to plug in. The meter at the top moves when it hears sound, and shows the tempo once it has found one.",
          "Press a scene. Scenes are the buttons along the bottom, or the number keys. Each is a complete look.",
          "Add your lights. In the Lights panel on the left, WLED devices on your network are listed by themselves: press Add. Or type an address. No hardware yet? Add virtual lights, lay them out, and connect them to real hardware later.",
          "Arrange the stage. Drag each light to where it is in the room. Patterns that sweep across the lights follow this layout.",
          "Make it yours. The panel on the right holds the scene that is playing. Add an effect, change its colours, then press \"Save as scene\".",
        ],
      },
      { head: "Where things are" },
      {
        list: [
          "Left: your lights and groups of lights.",
          "Middle: the stage, a live picture of what the lights are showing.",
          "Right: the scene, and the effects that make it up.",
          "Bottom: your scenes. Top: Edit, Live and Timeline views, the sound meter, brightness, and Play, Stop and Output. darkRGB starts stopped: press Play to light up.",
          "The gear opens Settings. \"Full layout\", at the top of the right panel, shows every control; the simple layout shows what most shows need.",
        ],
      },
    ],
  },
  {
    id: "lights",
    title: "Lights",
    blocks: [
      { head: "Adding lights" },
      {
        list: [
          "WLED devices on your network appear under \"Add a WLED device\". Press Add. If none appear, type the device's IP address, or scan the network.",
          "sACN and Art-Net pixel controllers: choose \"Add an sACN or Art-Net controller\" and give the address, the first universe and the number of LEDs.",
          "A computer's own lights (keyboards, memory, fans): start the free OpenRGB program on that computer, switch on its SDK server, and choose \"Add a computer's own lights (OpenRGB)\".",
          "A strip on a USB cable: an Arduino, an ESP or a WLED board running a sketch that takes the Adalight protocol. Choose \"Add a strip on a USB cable (serial)\", pick the port, the number of LEDs and the speed the sketch is set to. Not yet tried on a real strip.",
          "Virtual lights exist only on screen. Choose \"Add a virtual light\", pick a strip or a matrix and its size.",
          "Demo lights are a ready-made set of virtual lights. One switch adds or removes them.",
        ],
      },
      { head: "Planning before you have the hardware" },
      {
        steps: [
          "Add a virtual light for each strip or matrix you intend to put up, and name it.",
          "Drag them into place on the stage, bend strips into shape, group them, and build your scenes.",
          "When the real hardware is up, open the virtual light in the Lights panel and choose \"Connect to real hardware\". Pick the WLED device or give the controller's address.",
        ],
      },
      "The light keeps its place, its shape, its group and everything that plays on it. A single strip takes the number of LEDs the device really has.",
      { head: "On the stage" },
      {
        list: [
          "Drag a light to move it. Drag its round handle to turn it, or type an angle.",
          "Shift+click picks several; Shift+drag, or the Select button, draws a box. Double-click picks a light's whole group.",
          "Shape: bend a strip into an arch, circle, star, or a line of your own.",
          "Cut into zones: split a strip into parts that are lights of their own, so the ends can play one effect and the middle another. Open the strip in the Lights panel and choose \"Cut into zones\"; \"Make it one strip again\" undoes it.",
          "A strip snaked back and forth into rows: open it and choose \"It is snaked into a matrix\", then say which corner the first LED is in and which way the LEDs run. A small drawing shows the order.",
          "Turning a matrix says how it hangs in the room. Patterns on it stay level.",
          "Fit brings everything back into view.",
          "\"Light by light\", under the stage, shows each light as a card with its own picture and the effects playing on it. \"Add an effect\" on a card adds one for that light alone.",
          "Right-click a light, an effect, a scene or a pad for what can be done with it.",
        ],
      },
      { head: "Groups of lights" },
      "A group is a named set of lights, such as Roof or Stage left. Press \"New group\" at the top of the Lights panel and drag lights into it, or pick lights on the stage and choose Group. Any effect can then play on the group, and on lights you add to it later.",
      { head: "Each light's settings" },
      {
        list: [
          "LEDs: how many the light has, typed in, or for a matrix its columns and rows. Change it whenever the hardware changes. On a light cut into zones, LEDs added or taken off come at the end of the last zone. For a WLED light, \"Read from WLED\" asks the device, as after changing it on its WLED page.",
          "Brightness limit: the most this light will ever show.",
          "In the full layout: gamma, a power limit in amps, a delay to line it up with slower lights, the colour order for sACN and Art-Net, and smoother dim levels.",
          "The switch beside a light stops sending to it without removing it.",
          "WLED page: the globe on a WLED light's row opens its own settings (its LED count, pins, Wi-Fi, power limit) in your browser, without typing its address. In the desktop app, \"In a window\" in the light's settings opens it in a darkRGB window instead; links in it that lead anywhere else open in your browser. It is also on the light's right-click menu.",
          "While darkRGB sends to a WLED light, WLED shows what darkRGB sends: effects chosen on WLED's own page show only once darkRGB stops (Stop or Disconnect). Its settings pages work either way.",
        ],
      },
    ],
  },
  {
    id: "test-patterns",
    title: "Test patterns: finding and wiring your LEDs",
    blocks: [
      "Test patterns, in the Lights panel under the list of lights, show the lights something plain in place of the show, to check how they are wired. Pick a light, or every light, and a pattern. It shows at once, even while darkRGB is stopped, until you choose End test (in the panel or on the stage). Nothing about it is saved.",
      {
        list: [
          "One LED: lights one LED by its number, counted from 1 at the end the data wire goes in. − and + step it; Walk steps it along by itself. WLED counts from 0, and the panel says that number too.",
          "Zebra: on and off in turn, one at a time or in runs, to count LEDs and see gaps.",
          "Colour blocks: runs of red, green and blue (or red, yellow and blue), every 5 or any number. If the first block is not red, the light's colour order is set wrong.",
          "Middle: the middle LED of a strip (the two middle ones when it has an even number); a cross through a matrix.",
          "Quarters: red, green, blue and white quarters from the start; on a matrix, its four corners, to see which way up it is.",
          "Ends: the first LED green and the last red, to see which way it runs.",
          "Count marks: the first LED green, then every tenth white and every fiftieth yellow, numbered on the stage.",
          "One colour: every LED red, green, blue or white, for the colour order and the power supply at full.",
          "Chase: one LED running from the first to the last.",
        ],
      },
      "The stage shows the pattern too, with the numbers of the LEDs it marks. It has a brightness of its own, so a dimmed show does not hide it. On one light, the others are dark unless \"The show plays on the other lights\" is on. Disconnected, nothing is sent at all.",
    ],
  },
  {
    id: "scenes",
    title: "Scenes",
    blocks: [
      "A scene is a complete look: a set of effects with their settings. The panel on the right always shows one scene's effects, and its heading says which.",
      { head: "Making and saving" },
      {
        list: [
          "Change the effects on the right and the lights change at once.",
          "\"Save as scene\" keeps what is playing under a name. It gets a number key if one is free.",
          "After changing a scene, the heading reads \"changed since it was saved\". \"Save changes to…\" keeps the change; pressing the scene's button again throws it away.",
        ],
      },
      { head: "Next, and what a scene suits" },
      "Next and Previous are in the scenes bar and in the Live view. The small arrow beside Next chooses where it goes: the next scene in the list, the next of the same kind, or one that suits the part of the song playing right now. Say what a scene suits in its own menu: any part, quiet parts, in between, or big parts. Autopilot goes by the same.",
      "In Settings, under Live and keys, a change of scene can fade, and the fade can look seven ways: a fade, brighten, through black, through white, a wipe, an iris, a dissolve. With sets of scenes, the number keys can play the scenes of the set in use by their place instead of each scene keeping its own key.",
      { head: "Changing a scene without playing it" },
      "Open the arrow beside a scene and choose \"Change it without playing it\", or use Change in the scene manager. The scene opens in the right panel and the stage shows it, while your real lights go on playing what they were. Press Done to keep the changes, or \"Put it on the lights\" to play it.",
      { head: "The scene manager" },
      "\"Manage scenes\", at the bottom left, opens it.",
      {
        list: [
          "In this show: play, change or delete any scene.",
          "Add a scene: ready-made sets of six, sixty-seven ready-made scenes, looks you have kept from other shows, or a new empty scene.",
          "Find a scene by typing part of its name.",
        ],
      },
      { head: "Ready-made sets" },
      "In the scene manager, under Add a scene: House and techno, Rock, Hip-hop and R&B, Chill and lounge, and three in time with the beat: In time, Sway (for slower songs) and Left, right, centre (for several lights). Each brings six scenes that go together, two calm, two steady and two big, filed in a set of their own, and starts using that set, so Next and autopilot move between them as the song builds and drops.",
      { head: "Kinds of scene of your own" },
      "Besides quiet, in between and big, you can name kinds of your own in Settings, under Live and keys (Chorus, Build-up, Slow). Give a scene its kind from its menu; Next can then go to the next scene of that kind, and a pad in the Live view can do the same.",
      { head: "Sets of scenes" },
      "A set is a group of scenes for one occasion: dinner, a party, Christmas. Make sets in the scene manager and file scenes in them. Choose the set in use there or from the list at the bottom left. The scene buttons, the next and previous keys and autopilot keep to the set in use. A scene filed in \"Every set\" is always offered.",
      { head: "Autopilot" },
      "Autopilot changes scene by itself every few bars and when the song changes, choosing calm scenes for quiet parts and big ones for drops. Each scene's arrow has a switch to keep autopilot away from it.",
    ],
  },
  {
    id: "effects",
    title: "Effects",
    blocks: [
      "An effect is one thing happening on the lights: a spectrum, a pulse on the beat, falling snow. A scene is a stack of them; those higher in the list are drawn over those below.",
      { head: "Adding one" },
      "Press \"Add an effect\". Each tile shows what the effect looks like; point at one, or press its ⓘ, to see it move and read what it does. Sections fold from their headings, and the same button closes the list again.",
      {
        list: [
          "\"Reacts to\" shows only effects that follow the bass, the mids, the highs, the beat, hits or the tune, or none at all.",
          "The effects from LedFx come first. darkRGB's own first effects are under \"Older effects\" at the end.",
          "The pin on a tile keeps it at the top under Pinned; right-click a tile to hide it. Hidden effects are listed at the bottom to bring back.",
        ],
      },
      { head: "A few to know" },
      {
        list: [
          "Alternating flash: colours repeating along the lights, A B A B or A B C, each colour's blocks flashing in turn. Size the blocks by how many there are, or by a percentage of the length.",
          "Formula, under Write your own: a pattern you write, with one formula for the colour of each LED and one for how bright it is. wave(x * 2 - beat) is a wave rolling right; pulse(r * 3 - beat, 0.3) is rings going out; y > 1 - bass is a bar that jumps with the bass. The (?) by each box lists what can be used.",
          "In time with the beat: Sine wave, Side to side (left and right, sides and middle, top and bottom, corners, or light by light), Swell, Fill up and Colour step. Their Rate is how many cycles to a beat: 4× is four a beat, 1× one a beat, ⅛× one every eight beats. With no tempo found, they keep time as if at 120 beats a minute. Under a flash limit, all but Sine wave halve their rate until they are within it.",
          "Screen colours: the colours on your screen, around its edges for a strip behind a monitor, across it, one colour for the room, or the picture on a matrix. Press \"Share the screen\" in its settings and choose the screen or a window. If the app's window cannot share, open darkRGB in a browser on the same computer and share from there.",
        ],
      },
      { head: "Pictures that move" },
      "The effect \"Moving picture\" plays a GIF or a piece of video on a matrix. Choose the file in the effect's settings. It can play at its own speed, or one showing to one, two, four or eight beats. Of a video, up to the first minute is kept, without sound. Files you have used are listed there to choose again.",
      { head: "Its settings" },
      {
        list: [
          "Click an effect to open it; click its heading again to close it.",
          "Colours: a built-in palette or one of your own.",
          "Plays on: all lights, only strips, only matrices, a group, or single lights. With several single lights chosen, \"Name these as a group\" makes a group of them.",
          "Each light on its own: off draws the effect once across all the lights; on gives every light the whole effect.",
          "Strength: how strongly it shows over what is below.",
          "The eye hides an effect without removing it.",
        ],
      },
      { head: "Tools for any pattern" },
      {
        list: [
          "Angle: turn the pattern, in steps of 45° with the two buttons.",
          "In the full layout: Spin, Mirror, Repeat, Kaleidoscope, Slide along, Blocks (several LEDs act as one), Blur (softens it), a spread from light to light, and Colour shift.",
          "Laid on the lights (full layout, for an effect on more than one light): across the stage, by where the lights are; on each light, every light getting the whole effect; or end to end, one line through every LED in the order they are wired.",
        ],
      },
      { head: "Sliders that follow the music" },
      "In the full layout, the small wave beside a slider ties it to something: loudness, bass, mids, highs, the beat, hits, the song's energy, the note being played, a shape in time with the music, or a fader in the Live view. Tie Colour shift to the note and any effect's colours follow the tune. \"By how much\" sets the range and Smoothing calms it.",
      { head: "Folders" },
      "\"New folder\" makes a folder; drag effects onto it. A folder switches or dims everything in it at once, \"Everything inside plays on\" points all its effects at the same lights, and \"Everything inside listens to\" gives them all the same part of the sound. A folder can be kept through scene changes, for things you play by hand.",
      { head: "Listing by lights" },
      "\"By lights\", above the list, sorts the effects under the lights and groups they play on.",
    ],
  },
  {
    id: "sound",
    title: "Sound and the beat",
    blocks: [
      "darkRGB hears what the computer is playing. The meter at the top shows it; click it to choose another source, such as a microphone.",
      {
        list: [
          "It follows loudness, bass, mids and highs, single hits, the tempo, and how big this part of the song is.",
          "When the drums drop out, the tempo is kept from memory and picked up again when they return.",
          "Sound sensitivity, in the Live view and in Settings, makes everything react more or less.",
          "\"Follow the song's energy\" makes quiet parts dimmer and calmer.",
        ],
      },
      { head: "If the lights are late" },
      "Reactions to a sound cannot be early. Things timed to the beat can: \"Lights lead the beat by\", in Settings under Sound, runs them a little ahead so they land with the kick. It is off until you set it. If your speakers themselves are late (Bluetooth), use \"Light delay\" instead.",
      { head: "Correcting the beat" },
      "In the Live view: ÷2 and ×2 for half and double time, the arrows to nudge it earlier or later, Tap to tap it in, and Beat 1 on the first beat of a bar. \"Follow the music\" undoes them.",
      { head: "The music player" },
      "The Music button at the top opens the player in any view, and the Live view has it as a panel of its own. Add songs from this computer (MP3, WAV, OGG, FLAC, M4A) with \"Add songs\" or by dropping them on it. darkRGB keeps a copy, plays them in this window, and reads each one whole first. While a song plays, the lights hear the song itself instead of the computer's sound: its exact beat, found over the whole song, and nothing else mixed in. \"Lights hear the song itself\" switches that off. Right-click a song to move it or take it out of the list. On another device, the player drives the computer's; the sound plays on the computer.",
      { head: "Songs darkRGB plays itself" },
      "A song in the player, or on the timeline, is read whole before it plays: its tempo, every beat and bar, and its parts. The player's bar shows the parts in colour (intro, verse, build, drop, breakdown, outro), and the Live view's \"The song right now\" says which part is playing and how long until the next. The tempo stays the song's own instead of wavering beat to beat, how big a moment is is judged against the whole song, and autopilot changes scene on the bar where a new part starts.",
      "\"Find the beat with\" in the player chooses the beat finder: darkRGB's own, or Beat This!, a neural network that also finds where bars start. Beat This! is fetched once (11 MB) the first time it is chosen, and reading a song with it takes a few seconds.",
      { head: "A song's tempo" },
      "Beat finders most often go wrong by reading a song at half, double or two thirds of its tempo. If the tempo is known, darkRGB reads the song at it and still finds where each beat falls in the sound. It is known from, first to last: a tempo you set, one looked up online, or one written in the file's tags (many songs carry one). A tick after the tempo in the song list means one is known.",
      "Right-click a song (or its ⋯) and choose Tempo… to set one by hand, or to forget the one you set.",
      "Looking a tempo up online is optional and happens only when you press \"Look up online\". It uses GetSongBPM: get a free key from getsongbpm.com, paste it into the Tempo… panel, and it stays on this computer. A lookup sends the key and the song's title and artist (from its tags, or from a name written \"Artist - Title\"), nothing else. Not every song is known there.",
      { head: "A new song, and holding the tempo" },
      "\"New song\" tells darkRGB the song has changed: it forgets the last song's tempo and listens afresh. \"Lock\" holds the tempo where it is, and the arrow beside it locks it to one you type, until you press it again; useful when a song has a long break or a beat the listening gets wrong. Both are in the Live view, beside the beat.",
    ],
  },
  {
    id: "live",
    title: "Playing live",
    blocks: [
      "The Live view is for performing: big pads for scenes, effects and actions, and the keyboard keys that go with them.",
      {
        list: [
          "A pad can switch its thing, act only while held, or fire an effect once.",
          "Customize sets the pads up: give a pad a key, change what a press does, add a pad for any effect, folder or group, or a ready-made flash, strobe or colour.",
          "Stop, Pause, Output, tap tempo, fire a beat, and next and previous scene all have pads and keys.",
          "Faders: speed, sound sensitivity, and four more that any slider can follow.",
          "The view is made of panels. Under Customize, drag a panel by its heading to move it, or a pad onto another pad or group; the eye hides a panel, and hidden panels are listed at the bottom to add back. \"The song right now\" shows the tempo, how big this part of the song is, and the note.",
          "Click a pad under Customize to set it up; its settings open just below it. Escape closes them.",
          "Pads go in groups of your own: under Customize pick a pad and type a group's name, or drag it onto a group. Pads with the same name sit together under it.",
          "Colour pads recolour everything that is playing. Pads can be spread over four pages.",
        ],
      },
      { head: "Play, Pause, Stop, Output and Disconnect" },
      "Play, Pause and Stop are at the top. Stop stops the effects and sends the lights black; the preview shows a dim still picture of the show so you can keep editing. Pause holds the picture where it is, on the lights and the preview. darkRGB starts stopped, so nothing lights up until you press Play; playing the timeline also starts it.",
      "Output (the power button) sends the lights black while the show plays on in the preview: handy for working on a show without lighting up the room. \"Connected\" in the Lights panel, switched off, stops sending anything at all, so the lights go back to their own (WLED shows its own effect again after a few seconds).",
      { head: "MIDI controllers" },
      "In Customize, choose MIDI on a pad and press the key or pad on your controller. Knobs and faders are set up in Settings under Live. A mixer or program that sends MIDI clock can drive the beat.",
      { head: "Other devices: another computer, a phone, a tablet" },
      "Any device on the same network can open darkRGB in its browser and use all of it. It is off until you switch it on: Settings, General, \"Other devices\". It starts at once; the address to open, a six-digit code and a QR code are shown there. Type the code on the other device, or scan the QR code with a phone's camera, which opens darkRGB and enters the code by itself. The first time, your computer may ask whether to let darkRGB on the network: allow it on private networks.",
      "A device that has entered the code is remembered, even after darkRGB restarts, and is listed under \"Remembered devices\" with Forget beside it. Forgetting a device disconnects it at once; switching the setting off disconnects every other device at once. \"On the network\" in the top bar shows while it is on. Updating darkRGB, this setting, and tempo lookups are kept to the computer itself, and songs play on the computer.",
      { head: "From anywhere, with Tailscale" },
      "If this computer and your phone or other computer are on Tailscale, the other device can open darkRGB from anywhere, not only at home. Switch \"Other devices\" on as above; Settings then also shows this computer's Tailscale address, marked \"on Tailscale\" (a 100.x.y.z address, port 7420). Open it on the other device with Tailscale on, and enter the code. There is no port to forward or open: Tailscale connects the two devices itself. The name Tailscale gives this computer works in place of the address too. If it does not connect on Windows, check that the firewall lets darkRGB in on Tailscale's network.",
      { head: "On a phone" },
      "A phone gets a layout of its own. Live, Scene, Lights and Music are along the bottom (and Timeline in the full layout). Just above them are the scene playing (tap it for every scene, autopilot and Next's choices), the brightness and Next. At the top are Play or Pause, Stop and Output, and ⋯ for undo, your shows, the sound, Settings, Help and the layout.",
      "The stage on a phone is a picture: it scrolls with the page. To move lights, open Lights and choose Arrange. Hold a finger on an effect, a light or a scene for what can be done with it.",
    ],
  },
  {
    id: "timeline",
    title: "Timeline",
    blocks: [
      "The Timeline view lays a show out against a song.",
      {
        steps: [
          "Choose a song (MP3, WAV, OGG and the like), or drop the file on the Timeline view. Its outline is drawn and its tempo guessed for a beat grid. Play plays the song from this window with the lights.",
          "Click the Scenes lane to say which scene starts where.",
          "Drag in a pad's lane to hold that pad there: a flash, a strobe, a colour.",
          "Or press Record and Play, then perform. What you play is written down to tidy afterwards.",
        ],
      },
      "Clips move, stretch, snap to the beat and delete. A timeline can repeat.",
    ],
  },
  {
    id: "safety",
    title: "Flashing and safety",
    blocks: [
      "Fast flashing can trigger seizures in people with photosensitive epilepsy. Each show has a flash limit that holds flashing to three a second. A new show asks you to choose the first time something flashes fast; a live show starts with the limit off. With it off and other people present, the risk is yours to manage.",
      {
        list: [
          "The limit is in Settings, and as a switch in the Live view.",
          "Maximum brightness, in Settings, caps everything. Each light also has its own limit and, in the full layout, a power limit in amps.",
          "The power limit is an estimate for 5 volt strips. Set it a little under what your power supply gives.",
        ],
      },
    ],
  },
  {
    id: "shows",
    title: "Shows and saving",
    blocks: [
      "Everything saves itself as you go. Undo and redo are the arrows by the show's name, or Ctrl+Z and Ctrl+Shift+Z.",
      {
        list: [
          "Click the show's name for your library: open, start, copy, rename and delete shows.",
          "Effects, looks and palettes you keep are there too, to use in any show.",
          "A show can keep hours: lit from one time of day to another.",
        ],
      },
    ],
  },
  {
    id: "layouts",
    title: "Layouts, and NewSimple",
    blocks: [
      "Settings, General, has three layouts. Simple has what most shows need. Full has every control. NewSimple (Beta) is an experiment: a cleaner layout with big type and few words. A choice is kept on each device, and nothing in a show changes by switching.",
      {
        list: [
          "NewSimple has five places: Scenes, Pads, Effects, Lights and Music. On a wide screen they are on the left; on a phone, at the bottom.",
          "Pads: the Live view's pads, faders and Customize.",
          "An (i) or (?) by something explains it when pressed.",
          "Scenes: tap a tile to play it. Right-click a tile for more. Brightness, the tempo with Tap, and Autopilot are beside the preview.",
          "Effects: pick an effect for its main settings. All settings has everything else.",
          "Lights: the switch pauses a light, the globe opens its WLED page, and a tap on the light opens all of its settings.",
        ],
      },
    ],
  },
  {
    id: "assistants",
    title: "AI assistants: Claude or a local model",
    blocks: [
      "An AI program on this computer can make scenes, sets, patterns and light layouts for you. It works with any program that speaks MCP, such as Claude Desktop, Claude Code, or LM Studio with a model of your own.",
      {
        list: [
          "Settings, Extensions: switch on AI assistants and press Copy.",
          "Claude Desktop: Settings, Developer, Edit Config, and paste. LM Studio: edit mcp.json, and paste. Claude Code: choose its tab and run the line shown. Then restart the program.",
          "Keep darkRGB open and ask, for example: \"Look at my darkRGB lights and make a set of six scenes for a house party.\"",
        ],
      },
      { head: "What it can do" },
      {
        list: [
          "Look at your lights, scenes and sets; add and arrange planned lights, bent into shapes too; make and change scenes and sets; write new patterns with the Formula effect; keep palettes.",
          "Test its work: it plays a scene off to the side, without touching your lights, and gets a picture and a list of problems to fix.",
          "Play a scene, or stop, when you ask it to.",
        ],
      },
      { head: "What it cannot do" },
      "It cannot change the flash limit, your files, songs or settings, and it is not told your lights' addresses. Undo takes back anything it did, one step for each change; it can only take back its own. The names of your lights and scenes, and the previews, go to the model you use: with a local model they stay on this computer.",
    ],
  },
  {
    id: "extensions",
    title: "Extensions: switching parts off",
    blocks: [
      "Settings, Extensions, lists optional parts of darkRGB, each with a switch. If one causes trouble on your computer, switch it off: it stops working in the background, not only on the screen, and the rest of darkRGB carries on without it. Lights and shows are kept.",
      {
        list: [
          "Find WLED lights, MIDI controllers, OpenRGB, USB strips, Tailscale, Beat This!, Tempo lookup, WLED page windows and Test patterns. AI assistants are the one that is off until you switch it on.",
          "OpenRGB and USB lights stay in the show while switched off, and are sent nothing.",
          "The choice is kept on the computer darkRGB runs on. Other devices can see it but not change it.",
        ],
      },
    ],
  },
  {
    id: "updates",
    title: "Updating darkRGB",
    blocks: [
      "When a newer version is out, an \"Update to…\" button appears at the top. Settings, About, has the same, and \"Look for updates\" to ask now.",
      {
        list: [
          "On Windows the setup program opens and darkRGB closes; open it again when the setup is done.",
          "As an AppImage on Linux, the new one takes this one's place and darkRGB starts again.",
          "Installed from the .deb on Linux, you are asked for the computer's password, then darkRGB starts again.",
          "Run from the plain programs, the release page opens to download the new version.",
        ],
      },
      "The show is saved first. The download is checked against the release's list of checksums and thrown away if it does not match. darkRGB looks for a newer version when it starts and once a day; switch that off under About. Nothing is installed without the button.",
    ],
  },
  {
    id: "credits",
    title: "Credits",
    blocks: [
      "darkRGB is free software under the GNU General Public License, version 3 or later: you may use, study, share and change it.",
      { head: "LedFx" },
      "Many of the effects and gradients come from LedFx (GPL-3.0), by Austin Hodges and the LedFx contributors: Energy, Scroll, Wavelength, Power, Rain, Bands, Blocks, Magnitude, Pitch Spectrum, Spectrum, Bar, Multicolor Bar, BPM Strobe, Strobe, Scan, Energy 2, Melt, Marching, Crawler, Block Reflections, Gradient, Fade and Rainbow, and thirteen of its gradients. They were translated from LedFx's Python into darkRGB's Rust and fitted to its sound analysis; each file says so and what was changed. Thank you.",
      "Zones, transitions between scenes, blur, the light-by-light view and the GIF player were added because LedFx has them.",
      { head: "Beat This!" },
      "The optional beat finder is Beat This! (\"Accurate and Generalizable Beat Tracking\", ISMIR 2024), by the Institute of Computational Perception, JKU Linz, Austria, under the MIT licence, run through the beat-this Rust port by danigb (MIT). Its model is fetched from that port when chosen, not shipped with darkRGB.",
      { head: "GetSongBPM" },
      "Tempos looked up online come from GetSongBPM (getsongbpm.com), with each person's own key. darkRGB links back to it wherever such a tempo is shown.",
      { head: "Others" },
      {
        list: [
          "WLED, which most of the lights this was written for run.",
          "OpenRGB, whose published protocol the computer-lights output follows.",
          "Every library darkRGB is built with: their licences are in THIRD-PARTY-LICENSES.txt, which comes with each download.",
        ],
      },
    ],
  },
  {
    id: "trouble",
    title: "If something is wrong",
    blocks: [
      {
        list: [
          "No sound: the meter at the top says so. Click it and choose the source. On Linux, sound must be playing through PulseAudio or PipeWire.",
          "A WLED device is not found: type its IP address, or scan. It must be on the same network as this computer.",
          "A light is added but dark: check that the show is playing (Play at the top), that Output is on, that \"Connected\" is on in the Lights panel, the light's own switch there, and the brightness at the top. In WLED, another program sending to the device at the same time will make it flicker.",
          "Colours are wrong on an sACN or Art-Net controller: set its colour order in the light's settings (full layout).",
          "The beat is at half or double speed: use ×2 or ÷2 in the Live view.",
          "Lights land after the beat: see \"If the lights are late\" under Sound and the beat.",
        ],
      },
    ],
  },
];

const textOf = (topic: Topic): string =>
  [topic.title, ...topic.blocks.flatMap((b) => (typeof b === "string" ? [b] : "steps" in b ? b.steps : "list" in b ? b.list : [b.head]))]
    .join(" ")
    .toLowerCase();

/** The button that opens help. */
export function HelpButton() {
  return (
    <button type="button" className="icon-button" aria-label="Help" title="Help: a quick start, and how to use each part" onClick={() => helpTopic.set("start")}>
      <CircleHelp size={17} />
    </button>
  );
}

export function Help() {
  const open = useSyncExternalStore(helpTopic.subscribe, helpTopic.get);
  const [search, setSearch] = useState("");
  useEffect(() => {
    if (open === null) return;
    const close = (e: KeyboardEvent) => e.key === "Escape" && helpTopic.set(null);
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, [open]);
  if (open === null) return null;
  const words = search.trim().toLowerCase();
  const found = words === "" ? TOPICS : TOPICS.filter((t) => textOf(t).includes(words));
  const topic = found.find((t) => t.id === open) ?? found[0];
  return (
    <div
      className="dialog-backdrop"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) helpTopic.set(null);
      }}
    >
      <div className="dialog settings help" role="dialog" aria-modal="true" aria-label="Help">
        <nav className="settings-nav" aria-label="Help topics">
          <h2>Help</h2>
          <label className="picker-search">
            <Search size={13} aria-hidden />
            <input
              type="search"
              placeholder="Search help"
              aria-label="Search help"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              onKeyDown={(e) => e.key !== "Escape" && e.stopPropagation()}
            />
          </label>
          {found.map((t) => (
            <button key={t.id} type="button" className={t.id === topic?.id ? "selected" : ""} aria-current={t.id === topic?.id} onClick={() => helpTopic.set(t.id)}>
              {t.title}
            </button>
          ))}
          {found.length === 0 && <p className="hint">Nothing about that.</p>}
        </nav>
        <div className="settings-page">
          <div className="settings-head">
            <h2>{topic?.title ?? "Help"}</h2>
            <button type="button" className="icon-button" aria-label="Close help" onClick={() => helpTopic.set(null)}>
              <X size={16} />
            </button>
          </div>
          <div className="settings-body help-body">
            {topic?.blocks.map((block, i) =>
              typeof block === "string" ? (
                <p key={i}>{block}</p>
              ) : "head" in block ? (
                <h3 key={i}>{block.head}</h3>
              ) : "steps" in block ? (
                <ol key={i}>
                  {block.steps.map((step) => (
                    <li key={step}>{step}</li>
                  ))}
                </ol>
              ) : (
                <ul key={i}>
                  {block.list.map((item) => (
                    <li key={item}>{item}</li>
                  ))}
                </ul>
              ),
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
