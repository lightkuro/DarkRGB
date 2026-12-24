// The settings window. Things that are set once and left alone live
// here, so the main screen stays about the lights.

import {
  AppWindow,
  AudioLines,
  AudioWaveform,
  Bot,
  Check,
  Copy,
  Cable,
  Cpu,
  FolderOpen,
  Gauge,
  Grid2x2Check,
  Info,
  Keyboard,
  Lightbulb,
  Piano,
  Puzzle,
  Radar,
  Save,
  ShieldCheck,
  SlidersHorizontal,
  X,
  Trash2,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import changelog from "../../../CHANGELOG.md?raw";
import {
  fullPref,
  newSimplePref,
  useNewSimple,
  engine,
  libraryOpen,
  perFrame,
  settingsPage,
  useFull,
  useHello,
  useLibrary,
  useSettingsPage,
  useShow,
  useStatus,
  MOOD_NAMES,
  type ExtensionId,
  type Action,
  type Launch,
  type NextWay,
  type NumberKeys,
  type SettingsPage,
  type Show,
  type Transition,
} from "../engine";
import { AudioControls, Tempo } from "./AudioMeter";
import { DemoSwitch } from "./DevicePanel";
import { KeyAssign, Keycap, modeNote } from "./Keys";
import { MidiSettings } from "./Midi";
import { ConfirmButton, InfoTip, NameField, Slider, Switch } from "./ui";

const PAGES: { id: SettingsPage; name: string; icon: ReactNode }[] = [
  { id: "general", name: "General", icon: <SlidersHorizontal size={15} /> },
  { id: "sound", name: "Sound", icon: <AudioLines size={15} /> },
  { id: "lights", name: "Lights", icon: <Lightbulb size={15} /> },
  { id: "live", name: "Live and keys", icon: <Keyboard size={15} /> },
  { id: "show", name: "Show", icon: <Save size={15} /> },
  { id: "extensions", name: "Extensions", icon: <Puzzle size={15} /> },
  { id: "about", name: "About", icon: <Info size={15} /> },
];

const setLimit = perFrame((limit: number) => engine.quiet({ type: "set_master", limit }));
const setDelay = perFrame((delay_ms: number) => engine.quiet({ type: "set_audio", delay_ms }));
/** The ways a change of scene can look, as the engine names them. */
export const TRANSITIONS: { id: Transition; name: string; hint: string }[] = [
  { id: "fade", name: "A fade", hint: "One scene fades out as the other fades in." },
  { id: "brighten", name: "Brighten", hint: "The new scene comes up over the old, which then fades. Never darker than either." },
  { id: "through_black", name: "Through black", hint: "Down to dark, then up into the new scene." },
  { id: "through_white", name: "Through white", hint: "Up to white, then down into the new scene." },
  { id: "wipe", name: "A wipe", hint: "The new scene crosses the stage from the left." },
  { id: "iris", name: "An iris", hint: "The new scene opens out from the middle of the stage." },
  { id: "dissolve", name: "A dissolve", hint: "LED by LED, in no order." },
];

/** The ways Next can choose a scene. */
export const NEXT_WAYS: { id: NextWay; name: string; short: string; hint: string }[] = [
  { id: "order", name: "The next in the list", short: "in order", hint: "Scenes are stepped through in the order they are listed." },
  {
    id: "alike",
    name: "The next of the same kind",
    short: "same kind",
    hint: "From a scene made for quiet parts to the next one made for quiet parts, and so on. Set what a scene suits in its menu.",
  },
  {
    id: "song",
    name: "One that suits the song right now",
    short: "by the song",
    hint: "A quiet part of the song brings the next scene made for quiet parts, a big part one made for big parts.",
  },
];

const setFade = perFrame((fade: number) => engine.quiet({ type: "set_live", fade }));
const setDynamics = perFrame((dynamics: number) => engine.quiet({ type: "set_audio", dynamics }));
const setLead = perFrame((lead_ms: number) => engine.quiet({ type: "set_audio", lead_ms }));

/** A setting with its explanation underneath; in NewSimple, behind an (i). */
function Row({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  const fresh = useNewSimple();
  return (
    <div className="setting">
      <div className="setting-text">
        <span className="setting-title">
          {title}
          {fresh && hint && <InfoTip label={`About ${title.toLowerCase()}`}>{hint}</InfoTip>}
        </span>
        {hint && !fresh && <span className="hint">{hint}</span>}
      </div>
      <div className="setting-control">{children}</div>
    </div>
  );
}

function General() {
  const full = useFull();
  const fresh = useNewSimple();
  const layout = fresh ? "new" : full ? "full" : "simple";
  const choose = (next: "simple" | "full" | "new") => {
    newSimplePref.set(next === "new");
    if (next !== "new") fullPref.set(next === "full");
  };
  return (
    <>
      <div className="field">
        <span className="field-head">
          <span>
            Layout
            <InfoTip label="About the layouts">
              Simple has what most shows need. Full has every control. NewSimple is an experiment: a cleaner layout
              with five places and bigger type.
            </InfoTip>
          </span>
        </span>
        <div className="segmented" role="radiogroup" aria-label="Layout">
          {(
            [
              ["simple", "Simple"],
              ["full", "Full"],
              ["new", "NewSimple"],
            ] as const
          ).map(([id, name]) => (
            <button
              key={id}
              type="button"
              role="radio"
              aria-checked={layout === id}
              className={layout === id ? "selected" : ""}
              onClick={() => choose(id)}
            >
              {name}
              {id === "new" && <span className="beta-tag">Beta</span>}
            </button>
          ))}
        </div>
      </div>
      <p className="hint">
        {fresh
          ? "NewSimple is an experiment and may change. Its All settings buttons reach every control."
          : full
          ? "Full shows every control: folders and groups, which part of the sound an effect hears, how effects mix, keys on everything, and every setting."
          : "Simple shows what most shows need and looks after the rest. Full adds folders and groups, which part of the sound an effect hears, how effects mix, keys on everything, and every setting."}{" "}
        Nothing in a show is lost by switching. This choice is kept on this device.
      </p>
      <DemoSwitch />
      <Remote />
    </>
  );
}

/** When something happened, in words: "just now", "5 minutes ago", a date. */
function ago(seconds: number): string {
  const since = Date.now() / 1000 - seconds;
  if (since < 90) return "just now";
  if (since < 3600) return `${Math.round(since / 60)} minutes ago`;
  if (since < 86400) return `${Math.round(since / 3600)} hours ago`;
  return new Date(seconds * 1000).toLocaleDateString();
}

/**
 * An address in Tailscale's range. The engine only listens on one there
 * when it is on Tailscale's own interface, so in this list it is Tailscale.
 */
function onTailscale(address: string): boolean {
  const [a, b] = address.split(".").map(Number);
  return a === 100 && b !== undefined && b >= 64 && b < 128;
}

/** Letting another computer, a phone or a tablet on the network open darkRGB. */
function Remote() {
  const status = useStatus();
  const [qrAt, setQrAt] = useState(0);
  const remote = status?.remote;
  if (!remote) return null;
  const addresses = remote.addresses ?? [];
  const code = remote.code ? `${remote.code.slice(0, 3)} ${remote.code.slice(3)}` : null;
  const devices = remote.devices ?? [];
  const qrAddress = addresses[Math.min(qrAt, addresses.length - 1)];
  return (
    <>
      <h3 id="other-devices">Other devices</h3>
      <div className="field inline">
        <span>
          Open darkRGB from other devices on this network
          <span className="hint">
            {" "}
            A computer, phone or tablet on the same network can open darkRGB in its browser after typing a code
            shown here. If this computer is on Tailscale, so can your devices on Tailscale, from anywhere. Off
            until you switch it on.
          </span>
        </span>
        <Switch
          checked={remote.on}
          label="Open darkRGB from other devices on this network"
          disabled={!remote.local || !remote.available}
          onChange={(enabled) => engine.send({ type: "set_remote", enabled })}
        />
      </div>
      {!remote.local ? (
        <p className="hint">This device is connected over the network. Only the computer running darkRGB can change this.</p>
      ) : !remote.available ? (
        <p className="hint">Not available: this computer gave darkRGB no random numbers to make a code with.</p>
      ) : remote.on ? (
        <div className="remote-code">
          {remote.error && <p className="callout error">Could not open darkRGB to the network fully: {remote.error}.</p>}
          {addresses.length > 0 && code && (
            <div className="remote-open">
              <div>
                <p>
                  On the other device, open{" "}
                  {addresses.map((a, i) => (
                    <span key={a}>
                      {i > 0 && " or "}
                      <strong>{`http://${a}:${remote.port}`}</strong>
                      {onTailscale(a) && " (on Tailscale)"}
                    </span>
                  ))}{" "}
                  in a browser and enter this code:
                </p>
                <p className="code" aria-label={`Pairing code ${code}`}>
                  {code}
                </p>
                <p className="hint">
                  Or scan the square with a phone's camera: it opens darkRGB and enters the code by itself.
                </p>
              </div>
              {qrAddress && (
                <figure className="remote-qr">
                  <img
                    src={`/api/remote-qr.svg?address=${encodeURIComponent(qrAddress)}&c=${remote.code}`}
                    width={150}
                    height={150}
                    alt={`QR code that opens http://${qrAddress}:${remote.port} and enters the code`}
                  />
                  {addresses.length > 1 && (
                    <figcaption>
                      <button type="button" className="link-button hint" onClick={() => setQrAt((qrAt + 1) % addresses.length)}>
                        {qrAddress}
                        {onTailscale(qrAddress) ? " on Tailscale" : ""} · another address
                      </button>
                    </figcaption>
                  )}
                </figure>
              )}
            </div>
          )}
          <p className="hint">
            Your computer may ask whether to let darkRGB on the network: allow it on private networks. The code is
            new each time darkRGB starts; a device that has entered it is remembered until you forget it below.
            {!remote.kept && " Started with one show file, this lasts until darkRGB closes."}
          </p>
        </div>
      ) : null}
      {remote.local && devices.length > 0 && (
        <div className="paired-devices">
          <h4>Remembered devices</h4>
          <ul>
            {devices.map((d) => (
              <li key={d.id}>
                <span className="paired-name">
                  {d.name}
                  {d.connected && <span className="paired-now">connected</span>}
                </span>
                <span className="hint">
                  {d.address} · last seen {ago(d.last_seen)} · paired {new Date(d.paired * 1000).toLocaleDateString()}
                </span>
                <button
                  type="button"
                  className="button small subtle"
                  title="It will have to enter the code again, and is disconnected now"
                  onClick={() => engine.send({ type: "forget_device", id: d.id })}
                >
                  Forget
                </button>
              </li>
            ))}
          </ul>
          {devices.length > 1 && (
            <ConfirmButton
              label="Forget all devices"
              confirmLabel="Click again to forget every device"
              className="button small subtle"
              onConfirm={() => engine.send({ type: "forget_all_devices" })}
            >
              Forget all devices
            </ConfirmButton>
          )}
        </div>
      )}
    </>
  );
}

function Sound({ show }: { show: Show }) {
  const full = useFull();
  return (
    <>
      <AudioControls />
      <Slider
        label="Follow the song's energy"
        min={0}
        max={1}
        value={show.audio.dynamics}
        format={(v) => (v === 0 ? "Off" : `${Math.round(v * 100)}%`)}
        onChange={setDynamics}
      />
      <p className="hint">
        Makes the quiet parts of a song dimmer and calmer, so the big parts land harder. Off treats every part
        of a song alike. Effects you play by hand are never held back.
      </p>
      <Slider
        label="Lights lead the beat by"
        min={0}
        max={250}
        step={5}
        value={show.audio.lead_ms ?? 0}
        format={(v) => (v === 0 ? "Nothing" : `${Math.round(v)} ms`)}
        onChange={setLead}
      />
      <p className="hint">
        Off unless you set it. A light that reacts to a sound can never be early: it happens when the sound is
        heard. But once a steady tempo is found, the next beat is known before it comes, so things timed to the
        beat (pulses on the beat, effects that count in beats, scene changes on the beat) can run this much
        ahead and land with the sound. Raise it if they land after the kick on your lights.
      </p>
      {(full || show.audio.delay_ms > 0) && (
        <>
          <Slider
            label="Light delay"
            min={0}
            max={500}
            step={5}
            value={show.audio.delay_ms}
            format={(v) => (v === 0 ? "None" : `${Math.round(v)} ms`)}
            onChange={setDelay}
          />
          <p className="hint">
            Makes the lights wait this long before following the sound. Use it when the lights are ahead of what you
            hear, which happens with Bluetooth speakers and some TVs. Most Bluetooth speakers need 100 to 250 ms.
          </p>
        </>
      )}
    </>
  );
}

/**
 * How many times a second a string of LEDs can be refreshed. The common
 * kinds (WS2812 and relatives) take about 30 millionths of a second per
 * LED, plus a pause between frames, whatever is driving them.
 */
function ceiling(leds: number): number {
  return Math.floor(1 / (leds * 30e-6 + 300e-6));
}

/** Minutes after midnight as a time of day, 17:05. */
export function clock(minute: number): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${two(Math.floor(minute / 60) % 24)}:${two(minute % 60)}`;
}

/** A time of day, as a time field gives it, in minutes after midnight. */
function minutes(text: string): number | null {
  const match = /^(\d{1,2}):(\d{2})/.exec(text);
  if (!match) return null;
  const value = Number(match[1]) * 60 + Number(match[2]);
  return value < 1440 ? value : null;
}

function Lights({ show }: { show: Show }) {
  const full = useFull();
  const hello = useHello();
  const status = useStatus();
  const pixels = show.fixtures.reduce(
    (sum, f) => sum + (f.shape.type === "strip" ? f.shape.count : f.shape.cols * f.shape.rows),
    0,
  );
  const limited = show.flash.limit > 0;
  // Real lights that cannot refresh as often as the chosen frame rate.
  const slow = show.devices.filter((d) => d.kind === "wled" && ceiling(d.pixel_count) < show.output.frame_rate);
  return (
    <>
      <Slider
        label="Maximum brightness"
        min={0.05}
        max={1}
        value={show.master.limit}
        format={(v) => `${Math.round(v * 100)}%`}
        onChange={setLimit}
      />
      <p className="hint">
        What the brightness slider's 100% means. Lower it to protect a power supply that cannot run every LED at
        full white, or simply to make the lights easier on the eyes. Each light also has its own limit.
      </p>
      {(full || show.output.frame_rate !== 60) && (
        <>
          <div className="field">
            <span className="field-head">
              <span>Frames per second</span>
            </span>
            <div className="segmented" role="radiogroup" aria-label="Frames per second">
              {(hello?.frame_rates ?? [60]).map((rate) => (
                <button
                  key={rate}
                  type="button"
                  role="radio"
                  aria-checked={show.output.frame_rate === rate}
                  className={show.output.frame_rate === rate ? "selected" : ""}
                  onClick={() => engine.send({ type: "set_output", frame_rate: rate })}
                >
                  {rate}
                </button>
              ))}
            </div>
          </div>
          <p className="hint">
            60 suits most setups. If lights on WiFi stutter or lag behind, try 40 or 30: fewer frames are easier for a
            busy network and for the devices. 120 only helps short strips on a fast connection, because the LEDs
            themselves take time to refresh.
          </p>
          {slow.length > 0 && (
            <p className="callout note">
              At {show.output.frame_rate} a second these cannot keep up and will skip frames:{" "}
              {slow.map((d) => `${d.name} (${d.pixel_count} LEDs, about ${ceiling(d.pixel_count)} a second)`).join(", ")}.
            </p>
          )}
        </>
      )}

      <h3>Hours</h3>
      <Row
        title="Keep hours"
        hint={
          show.schedule.enabled
            ? `On at ${clock(show.schedule.on)}, off at ${clock(show.schedule.off)}, every day, by this computer's clock.`
            : "The lights come on and go off at set times every day. For a display that should not shine all night."
        }
      >
        <Switch
          checked={show.schedule.enabled}
          label="Keep hours"
          onChange={(enabled) => engine.send({ type: "set_schedule", enabled })}
        />
      </Row>
      {show.schedule.enabled && (
        <div className="hours">
          <label className="field inline">
            <span>On at</span>
            <input
              type="time"
              value={clock(show.schedule.on)}
              onChange={(e) => {
                const on = minutes(e.target.value);
                if (on !== null) engine.send({ type: "set_schedule", on });
              }}
            />
          </label>
          <label className="field inline">
            <span>Off at</span>
            <input
              type="time"
              value={clock(show.schedule.off)}
              onChange={(e) => {
                const off = minutes(e.target.value);
                if (off !== null) engine.send({ type: "set_schedule", off });
              }}
            />
          </label>
        </div>
      )}

      <h3>Flashing</h3>
      <Row
        title="Flash limit"
        hint={
          !limited
            ? "Off. Strobes and fast flashes run at full speed."
            : show.flash.strict
              ? "Strict: any change of a tenth of full brightness counts, at most three a second."
              : "At most three hard flashes a second. Faster ones are softened, on the lights and on this screen."
        }
      >
        <Switch
          checked={limited}
          label="Limit flashing"
          onChange={(on) => engine.send({ type: "set_flash", limit: on ? 3 : 0 })}
        />
      </Row>
      {limited && (full || show.flash.strict) && (
        <div className="segmented" role="radiogroup" aria-label="What counts as a flash">
          <button
            type="button"
            role="radio"
            aria-checked={!show.flash.strict}
            className={show.flash.strict ? "" : "selected"}
            onClick={() => engine.send({ type: "set_flash", strict: false })}
          >
            Hard flashes
          </button>
          <button
            type="button"
            role="radio"
            aria-checked={show.flash.strict}
            className={show.flash.strict ? "selected" : ""}
            onClick={() => engine.send({ type: "set_flash", strict: true })}
          >
            Strict
          </button>
        </div>
      )}
      <p className="hint">
        Flashing faster than about three times a second can trigger seizures in people with photosensitive
        epilepsy. With the limit on, strobes slow down to three a second and anything else that flashes the whole
        picture faster is softened. This choice is kept with the show, so a club night and a display on the lawn
        can each have their own. Leave it on when anyone you do not know will see the lights.
      </p>
      {limited && (full || show.flash.strict) && (
        <p className="hint">
          "Hard flashes" counts a change of a quarter of full brightness or more. "Strict" is the limit used for
          screens, a tenth; it also flattens most effects that follow fast music.
        </p>
      )}
      {full && status && (
        <p className="hint">
          Right now: {pixels} LEDs, {status.render.fps.toFixed(0)} frames a second,{" "}
          {status.render.frame_ms.toFixed(1)} ms of work for each.
        </p>
      )}
    </>
  );
}

const LAUNCHES: { id: Launch; name: string }[] = [
  { id: "now", name: "At once" },
  { id: "beat", name: "On the beat" },
  { id: "bar", name: "Every 4th beat" },
];

/** What a key is tied to, in words. */
export function actionName(action: Action, show: Show, effectName: (id: string) => string): string {
  switch (action.type) {
    case "scene":
      return `Scene: ${show.scenes.find((s) => s.id === action.id)?.name ?? "?"}`;
    case "colours":
      return `Colours: ${show.live.swatches?.find((s) => s.id === action.id)?.name ?? "?"}`;
    case "layer": {
      const layer =
        show.layers.find((l) => l.id === action.id) ??
        show.scenes.flatMap((s) => s.layers).find((l) => l.id === action.id);
      return `Effect: ${layer ? (layer.name ?? effectName(layer.effect)) : "?"}`;
    }
    case "layer_group": {
      const folder =
        show.layer_groups.find((g) => g.id === action.id) ??
        show.scenes.flatMap((s) => s.groups).find((g) => g.id === action.id);
      return `Folder: ${folder?.name ?? "?"}`;
    }
    case "light_group":
      return `Lights: ${show.light_groups.find((g) => g.id === action.id)?.name ?? "?"}`;
    case "stop":
      return "Stop and play";
    case "output":
      return "The lights' output";
    case "tap_tempo":
      return "Tap the tempo";
    case "hit":
      return "Fire a beat";
    case "next_scene":
      return "Next scene";
    case "next_of":
      return `Next scene for ${MOOD_NAMES[action.mood].toLowerCase()}`;
    case "next_of_kind":
      return `Next scene of the kind ${show.scene_kinds?.find((k) => k.id === action.id)?.name ?? "?"}`;
    case "prev_scene":
      return "Previous scene";
    case "pause":
      return "Pause and play on";
    case "downbeat":
      return "Beat one";
  }
}

const setIdleAfter = perFrame((after: number) => {
  const scene = engine.show.get()?.live.idle.scene ?? null;
  engine.quiet({ type: "set_idle", scene, after });
});

function LivePage({ show }: { show: Show }) {
  const full = useFull();
  const hello = useHello();
  const effectName = (id: string) => hello?.effects.find((e) => e.id === id)?.name ?? id;
  // Pads with keys, by key. Pads without one are set up in the Live view.
  const sorted = show.bindings
    .filter((b) => b.key)
    .sort((a, b) => (a.key ?? "").localeCompare(b.key ?? ""));
  return (
    <>
      <div className="field">
        <span className="field-head">
          <span>Scene changes happen</span>
        </span>
        <div className="segmented" role="radiogroup" aria-label="Scene changes happen">
          {LAUNCHES.map((l) => (
            <button
              key={l.id}
              type="button"
              role="radio"
              aria-checked={show.live.launch === l.id}
              className={show.live.launch === l.id ? "selected" : ""}
              onClick={() => engine.send({ type: "set_live", launch: l.id })}
            >
              {l.name}
            </button>
          ))}
        </div>
      </div>
      <p className="hint">
        Waiting for the beat makes a change land in time with the music even when you press a little early. With
        no steady beat to wait for, changes happen at once.
      </p>
      {(full || show.live.fade > 0) && (
        <>
          <Slider
            label="Scene changes fade over"
            min={0}
            max={5}
            step={0.1}
            value={show.live.fade}
            format={(v) => (v === 0 ? "No fade" : `${v.toFixed(1)} s`)}
            onChange={setFade}
          />
          {show.live.fade > 0 && (
            <label className="field inline">
              <span>
                The change looks like
                <span className="hint block">{TRANSITIONS.find((t) => t.id === (show.live.transition ?? "fade"))?.hint}</span>
              </span>
              <select
                aria-label="How a change of scene looks"
                value={show.live.transition ?? "fade"}
                onChange={(e) => engine.send({ type: "set_live", transition: e.target.value as Transition })}
              >
                {TRANSITIONS.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
              </select>
            </label>
          )}
        </>
      )}
      {show.scenes.length > 1 && (
        <label className="field inline">
          <span>
            Next goes to
            <span className="hint block">{NEXT_WAYS.find((w) => w.id === (show.live.next ?? "order"))?.hint}</span>
          </span>
          <select
            aria-label="Which scene Next goes to"
            value={show.live.next ?? "order"}
            onChange={(e) => engine.send({ type: "set_live", next: e.target.value as NextWay })}
          >
            {NEXT_WAYS.map((w) => (
              <option key={w.id} value={w.id}>
                {w.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {(show.scene_kinds?.length ?? 0) > 0 && (
        <div className="field">
          <span className="field-head">
            <span>Kinds of scene you made</span>
          </span>
          <ul className="kind-list">
            {show.scene_kinds!.map((k) => (
              <li key={k.id}>
                <NameField value={k.name} label={`Name of the kind ${k.name}`} onCommit={(name) => engine.send({ type: "rename_scene_kind", id: k.id, name })} />
                <span className="hint">{show.scenes.filter((sc) => sc.kind === k.id).length} scenes</span>
                <ConfirmButton label={`Remove the kind ${k.name}`} confirmLabel="Remove?" onConfirm={() => engine.send({ type: "remove_scene_kind", id: k.id })}>
                  <Trash2 size={14} />
                </ConfirmButton>
              </li>
            ))}
          </ul>
          <span className="hint">Give a scene a kind from its menu in the scenes bar. Next can keep to one kind.</span>
        </div>
      )}
      {(show.scene_sets?.length ?? 0) > 0 && (
        <label className="field inline">
          <span>
            Number keys play
            <span className="hint block">
              {(show.live.number_keys ?? "own") === "own"
                ? "A scene keeps the key it was given, whichever set is in use."
                : "Key 1 plays the first scene of the set in use, key 2 the second, up to 9. Scenes' own number keys rest."}
            </span>
          </span>
          <select
            aria-label="What the number keys play"
            value={show.live.number_keys ?? "own"}
            onChange={(e) => engine.send({ type: "set_live", number_keys: e.target.value as NumberKeys })}
          >
            <option value="own">Each scene's own key</option>
            <option value="set">The set in use, by place</option>
          </select>
        </label>
      )}
      <Tempo />
      <p className="hint">
        Tap in time with the music to set the tempo by hand when it is not being found, or is found wrong. The
        first tap counts as the first beat of four.
      </p>

      {show.scenes.length > 0 && (
        <>
          <h3>When the music stops</h3>
          <label className="field inline">
            <span>
              Change to
              <span className="hint block">And come back to what was playing when the music does.</span>
            </span>
            <select
              aria-label="The scene to change to when the music stops"
              value={show.live.idle.scene ?? ""}
              onChange={(e) =>
                engine.send({ type: "set_idle", scene: e.target.value === "" ? null : Number(e.target.value) })
              }
            >
              <option value="">Stay on what is playing</option>
              {show.scenes.map((scene) => (
                <option key={scene.id} value={scene.id}>
                  {scene.name}
                </option>
              ))}
            </select>
          </label>
          {show.live.idle.scene !== null && (full || show.live.idle.after !== 20) && (
            <Slider
              label="After this much silence"
              min={3}
              max={120}
              step={1}
              value={show.live.idle.after}
              format={(v) => `${Math.round(v)} s`}
              onChange={setIdleAfter}
            />
          )}
        </>
      )}

      <h3>Autopilot</h3>
      <Row
        title="Change scene by itself"
        hint="Moves on to another scene in time with the music. A scene you choose yourself plays its full turn first."
      >
        <Switch
          checked={show.live.auto.enabled}
          label="Autopilot"
          onChange={(auto) => engine.send({ type: "set_live", auto })}
        />
      </Row>
      {full && (
        <>
          <div className="field">
            <span className="field-head">
              <span>A new scene every</span>
            </span>
            <div className="segmented" role="radiogroup" aria-label="Bars per scene">
              {[2, 4, 8, 16].map((bars) => (
                <button
                  key={bars}
                  type="button"
                  role="radio"
                  aria-checked={show.live.auto.every_bars === bars}
                  className={show.live.auto.every_bars === bars ? "selected" : ""}
                  onClick={() => engine.send({ type: "set_live", every_bars: bars })}
                >
                  {bars} bars
                </button>
              ))}
            </div>
          </div>
          <div className="field inline">
            <span>
              Also when the song changes
              <span className="hint block">A drop or a breakdown brings the next scene at once.</span>
            </span>
            <Switch
              checked={show.live.auto.on_drops}
              label="Change scene when the song changes"
              onChange={(on_drops) => engine.send({ type: "set_live", on_drops })}
            />
          </div>
          <div className="field inline">
            <span>Shuffle the order</span>
            <Switch
              checked={show.live.auto.shuffle}
              label="Shuffle the order of scenes"
              onChange={(shuffle) => engine.send({ type: "set_live", shuffle })}
            />
          </div>
          <p className="hint">
            A bar is four beats. With no steady beat to count, a bar is taken as two seconds. A scene can be kept out
            of autopilot from its own menu in the scenes bar.
          </p>
        </>
      )}

      <MidiSettings />

      {full ? (
        <>
          <h3>Keys</h3>
          <p className="hint">
            Scenes, effects, folders and groups of lights get their keys where they are listed, or in the Live view
            under Customize. These belong to the whole show.
          </p>
          <KeyAssign action={{ type: "stop" }} label="Stop and play" />
          <KeyAssign action={{ type: "tap_tempo" }} label="Tap the tempo" />
          <KeyAssign action={{ type: "hit" }} label="Fire a beat" />
          <KeyAssign action={{ type: "next_scene" }} label="Next scene" />
          <KeyAssign action={{ type: "prev_scene" }} label="Previous scene" />
          <KeyAssign action={{ type: "pause" }} label="Pause and play on" />
          <KeyAssign action={{ type: "output" }} label="The lights' output" />
          <KeyAssign action={{ type: "downbeat" }} label="This is beat one" />
          <p className="hint">
            Firing a beat sets off every effect that waits for one, such as Beat pulse and Ripple, with or without
            music.
          </p>

          {sorted.length > 0 && (
            <>
              <h3>All keys</h3>
              <ul className="key-list">
                {sorted.map((binding) => (
                  <li key={binding.id}>
                    <Keycap binding={binding} />
                    <span className="key-what">{actionName(binding.action, show, effectName)}</span>
                    <span className="hint">{modeNote(binding)}</span>
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={`Remove the key ${binding.label || binding.key}`}
                      title="Remove this key"
                      onClick={() => engine.send({ type: "unbind", id: binding.id })}
                    >
                      <X size={14} />
                    </button>
                  </li>
                ))}
              </ul>
            </>
          )}
        </>
      ) : (
        <p className="hint">
          Keys for scenes and effects are set in the Live view, under Customize. The full layout has more here:
          how often autopilot changes scene, fades, and keys for stop, pause, tempo and the rest.
        </p>
      )}
    </>
  );
}

function ShowFile({ show }: { show: Show }) {
  const status = useStatus();
  const library = useLibrary();
  return (
    <>
      <NameField
        label="Name of this show"
        value={show.name}
        onCommit={(name) => engine.send({ type: "rename_show", name })}
      />
      <p className="hint">
        {status?.show_file
          ? `Every change is saved by itself to ${status.show_file}`
          : "This show is not being saved to a file."}
      </p>

      <h3>Other shows</h3>
      <div className="setting">
        <div className="setting-text">
          <span className="setting-title">Your shows</span>
          <span className="hint">
            {library.available
              ? `${library.shows.length === 1 ? "This is the only show" : `${library.shows.length} shows`} on this computer. `
              : ""}
            Open another show, start a new one, make copies, or bring one in from a file. The show's name in the
            top bar opens the same window.
          </span>
        </div>
        <div className="setting-control">
          <button
            type="button"
            className="button"
            onClick={() => {
              settingsPage.set(null);
              libraryOpen.set(true);
            }}
          >
            <FolderOpen size={15} /> Shows…
          </button>
        </div>
      </div>
      <p className="hint">
        Frames per second, sound source, speaker delay and maximum brightness belong to this computer, not to a
        show: they stay as they are when you open another show. The flash limit is kept with each show.
      </p>
    </>
  );
}

/** Renders the few Markdown features the changelog uses. */
/** A line of notes with its **bold** parts and [links](url) shown as such. */
function inline(text: string): ReactNode[] {
  return text.split(/(\*\*[^*]+\*\*|\[[^\]]+\]\([^)]+\))/).map((part, k) => {
    if (part.startsWith("**") && part.endsWith("**")) return <strong key={k}>{part.slice(2, -2)}</strong>;
    const link = /^\[([^\]]+)\]\(([^)]+)\)$/.exec(part);
    // Links to files in the source are shown as their words only.
    if (link) return link[2]!.startsWith("http") ? <a key={k} href={link[2]} target="_blank" rel="noreferrer">{link[1]}</a> : link[1];
    return part;
  });
}

function Notes({ text }: { text: string }) {
  const blocks: ReactNode[] = [];
  let items: string[] = [];
  const flush = () => {
    if (items.length) blocks.push(<ul key={blocks.length}>{items.map((i, k) => <li key={k}>{inline(i)}</li>)}</ul>);
    items = [];
  };
  for (const line of text.split("\n")) {
    if (line.startsWith("- ")) {
      items.push(line.slice(2));
      continue;
    }
    // A wrapped line continues the item before it.
    if (line.startsWith("  ") && items.length) {
      items[items.length - 1] += ` ${line.trim()}`;
      continue;
    }
    flush();
    if (line.startsWith("## ")) blocks.push(<h4 key={blocks.length}>{line.slice(3)}</h4>);
    else if (line.trim() && !line.startsWith("# ")) blocks.push(<p key={blocks.length}>{inline(line)}</p>);
  }
  flush();
  return <>{blocks}</>;
}

const HOW: Record<string, string> = {
  windows_setup: "The setup program opens and darkRGB closes; open darkRGB again when the setup is done.",
  app_image: "The new AppImage takes this one's place, and darkRGB starts again.",
  deb: "You will be asked for this computer's password, then darkRGB starts again.",
  manual: "This copy was not installed, so the release page opens to download the new one.",
};

/** Looking for a newer version, and installing it when asked. */
function Updates() {
  const status = useStatus();
  const update = status?.update;
  const here = status?.remote ? status.remote.local : true;
  if (!update) return null;
  if (!here) return <p className="hint">darkRGB is updated on the computer it runs on.</p>;
  const busy = ["checking", "downloading", "installing", "restart"].includes(update.state);
  const said: Record<string, string> = {
    idle: "",
    checking: "Looking for a newer version…",
    latest: `${update.current} is the newest version.`,
    available: `darkRGB ${update.latest} is out. This is ${update.current}.`,
    downloading: `Downloading ${update.latest}…`,
    installing: `Installing ${update.latest}…`,
    restart: "Closing darkRGB to finish the update…",
    failed: update.error ?? "That did not work.",
  };
  return (
    <div className="updates">
      <h3>Updates</h3>
      {said[update.state] && (
        <p className={update.state === "failed" ? "callout error" : update.state === "available" ? "callout note" : "hint"}>
          {said[update.state]}
        </p>
      )}
      {update.state === "downloading" && update.total > 0 && (
        <div className="update-progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round((100 * update.got) / update.total)}>
          <div style={{ width: `${(100 * update.got) / update.total}%` }} />
        </div>
      )}
      {update.state === "available" && (
        <>
          <p className="hint">{HOW[update.install ?? "manual"]} The show is saved first.</p>
          {update.notes && (
            <details className="update-notes">
              <summary>What's new in {update.latest}</summary>
              <div className="notes-body">
                <Notes text={update.notes} />
              </div>
            </details>
          )}
        </>
      )}
      <div className="update-actions">
        {update.state === "available" ? (
          <button type="button" className="button small" onClick={() => engine.send({ type: "install_update" })}>
            Update to {update.latest}
          </button>
        ) : (
          <button type="button" className="button small" disabled={busy} onClick={() => engine.send({ type: "check_update" })}>
            Look for updates
          </button>
        )}
        {update.page && (
          <a className="text-button" href={update.page} target="_blank" rel="noreferrer">
            Release page
          </a>
        )}
      </div>
      <div className="field inline">
        <span>
          Look for updates by itself
          <span className="hint"> When darkRGB starts and once a day. It asks GitHub what the newest version is; nothing is installed without the button.</span>
        </span>
        <Switch checked={update.automatic} label="Look for updates by itself" onChange={(on) => engine.send({ type: "set_update_check", on })} />
      </div>
    </div>
  );
}

function About() {
  const hello = useHello();
  return (
    <>
      <p className="about-version">
        <strong>darkRGB {hello?.version}</strong>
        {hello?.build ? ` (build ${hello.build})` : ""}
      </p>
      <p className="hint">
        A light show controller for WLED devices, sACN and Art-Net pixel controllers, OpenRGB and strips on a serial
        port. Free software under
        the GNU General Public License, version 3 or later: you may use, study, share and change it.
      </p>
      <p className="hint">
        It is built with other people's free software. Their licences are in the file THIRD-PARTY-LICENSES.txt
        that comes with each download.
      </p>
      <p className="hint">
        Many effects and gradients come from LedFx (GPL-3.0), by Austin Hodges and the LedFx contributors, translated
        from its Python into darkRGB's Rust: twenty-three effects and thirteen gradients, each file saying so and what
        was changed. Zones, transitions, blur, the light-by-light view and the GIF player are here because LedFx has
        them. Thank you. Thanks also to WLED and to OpenRGB. Help, under Credits, lists them all.
      </p>
      <Updates />
      <h3>What's new</h3>
      <div className="notes-body">
        <Notes text={changelog} />
      </div>
    </>
  );
}

/** The optional parts of darkRGB, in the order the Extensions page lists them. */
const EXTENSIONS: { id: ExtensionId; name: string; short: string; more: string; icon: ReactNode; desktop?: boolean }[] = [
  {
    id: "discovery",
    name: "Find WLED lights",
    short: "Spots lights on the network",
    more: "Listens for WLED lights announcing themselves (mDNS). Off, add lights by their address or by scanning the network.",
    icon: <Radar size={18} />,
  },
  {
    id: "midi",
    name: "MIDI controllers",
    short: "Pads and knobs",
    more: "Listens to MIDI controllers plugged into this computer. Off, darkRGB lets go of them and leaves MIDI alone.",
    icon: <Piano size={18} />,
  },
  {
    id: "openrgb",
    name: "OpenRGB",
    short: "Lights in and around a PC",
    more: "Sends to lights through an OpenRGB server. Off, OpenRGB lights stay in the show but are sent nothing, and their connection is closed.",
    icon: <Cpu size={18} />,
  },
  {
    id: "serial",
    name: "USB strips",
    short: "Strips on a USB cable",
    more: "Sends to strips on a serial port (Adalight). Off, they stay in the show but are sent nothing, and their ports are let go.",
    icon: <Cable size={18} />,
  },
  {
    id: "tailscale",
    name: "Tailscale",
    short: "Other devices over Tailscale",
    more: "With Other devices on, darkRGB also listens on this computer's Tailscale address. Off, only on home networks.",
    icon: <ShieldCheck size={18} />,
  },
  {
    id: "beat_this",
    name: "Beat This!",
    short: "Second beat finder",
    more: "A neural network that reads the songs darkRGB plays. Off, darkRGB's own beat finder is used.",
    icon: <AudioWaveform size={18} />,
  },
  {
    id: "tempo_lookup",
    name: "Tempo lookup",
    short: "Song tempos from GetSongBPM",
    more: "Looks a song's tempo up online with your own key. Off, nothing is sent to GetSongBPM.",
    icon: <Gauge size={18} />,
  },
  {
    id: "light_pages",
    name: "WLED page windows",
    short: "A light's page in its own window",
    more: "In the desktop app, a WLED light's page opens in a darkRGB window. Off, it opens in your browser.",
    icon: <AppWindow size={18} />,
    desktop: true,
  },
  {
    id: "assistants",
    name: "AI assistants",
    short: "Let Claude or a local model build for you",
    more: "Lets an AI program on this computer (through MCP) make scenes, sets, patterns and light layouts, and test them. It can also play scenes when you ask. It cannot change the flash limit, your files or settings, and your lights' addresses are not shared. Every change can be undone.",
    icon: <Bot size={18} />,
  },
  {
    id: "test_patterns",
    name: "Test patterns",
    short: "Find and check LEDs",
    more: "Patterns in the Lights panel for finding LEDs and checking wiring. Off, they are hidden and any shown stops.",
    icon: <Grid2x2Check size={18} />,
  },
];

/** A button that copies something, and says so. */
function CopyButton({ text, label }: { text: string; label: string }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 1800);
    return () => clearTimeout(timer);
  }, [copied]);
  return (
    <button
      type="button"
      className="button small"
      onClick={() => {
        navigator.clipboard.writeText(text).then(
          () => setCopied(true),
          () => engine.toast("error", "Could not copy. Select the text and copy it instead."),
        );
      }}
    >
      {copied ? <Check size={14} aria-hidden /> : <Copy size={14} aria-hidden />} {copied ? "Copied" : label}
    </button>
  );
}

/** What an assistant did, for the line under its setup. */
const ASSISTANT_DID: Record<string, string> = {
  get_show: "looked at the show",
  list_effects: "looked at the effects",
  describe_effects: "looked at the effects",
  list_palettes: "looked at the palettes",
  check_formula: "tried a formula",
  preview: "tried a scene",
  create_scenes: "made scenes",
  set_layout: "worked on the layout",
  check_show: "checked the show",
  save_palette: "kept a palette",
  remove: "removed something",
  play: "changed what plays",
  undo: "took back a change",
};

/** How to connect an AI program: what to copy, and where it goes. */
function AssistantSetup() {
  const [kind, setKind] = useState<"json" | "code">("json");
  const assistant = useStatus()?.assistant;
  if (!assistant?.command) return null;
  const { command, args, last } = assistant;
  const quoted = (word: string) => (/^[\w./:\\-]+$/.test(word) ? word : `"${word}"`);
  const text =
    kind === "json"
      ? JSON.stringify({ mcpServers: { darkrgb: { command, args: "ARGS" } } }, null, 2).replace(
          '"ARGS"',
          () => `[${args.map((a) => JSON.stringify(a)).join(", ")}]`,
        )
      : `claude mcp add darkrgb -- ${[command, ...args].map(quoted).join(" ")}`;
  return (
    <div className="assistant-setup">
      <div className="segmented" role="radiogroup" aria-label="Which program">
        {(["json", "code"] as const).map((id) => (
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={kind === id}
            className={kind === id ? "selected" : ""}
            onClick={() => setKind(id)}
          >
            {id === "json" ? "Claude Desktop, LM Studio…" : "Claude Code"}
          </button>
        ))}
      </div>
      <pre className="assistant-config">{text}</pre>
      <div className="assistant-foot">
        <CopyButton text={text} label="Copy" />
        <span className="assistant-where">
          {kind === "json" ? "Paste into its MCP settings, then restart it." : "Run in a terminal."}
          <InfoTip label="Where this goes" help>
            {kind === "json"
              ? "Claude Desktop: Settings, Developer, Edit Config. LM Studio: Program, Install, Edit mcp.json. If the file already has \"mcpServers\", add only the darkrgb part inside it. Keep darkRGB open while you use it."
              : "Then start Claude Code and ask it to look at your darkRGB show. Keep darkRGB open while you use it."}
          </InfoTip>
        </span>
      </div>
      {last && (
        <p className="assistant-last">
          Last: {ASSISTANT_DID[last.tool] ?? last.tool},{" "}
          {new Date(last.at * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
        </p>
      )}
    </div>
  );
}

/** Switches for the optional parts of darkRGB, to turn off one that misbehaves. */
function Extensions() {
  const status = useStatus();
  const here = status?.remote ? status.remote.local : true;
  const on = status?.extensions ?? {};
  return (
    <>
      <p className="extensions-lead">
        Optional parts of darkRGB. Switch one off if it causes trouble.
        <InfoTip label="About extensions">
          Off, an extension stops working in the background and its buttons are hidden. Lights and shows are kept. The
          choice stays on this computer.
        </InfoTip>
      </p>
      {!here && <p className="callout note">Only the computer darkRGB runs on can switch these.</p>}
      <ul className="extensions">
        {EXTENSIONS.map((e) => {
          const enabled = on[e.id] ?? e.id !== "assistants";
          return (
            <li key={e.id} className={enabled ? "" : "off"}>
              <span className="extension-icon" aria-hidden>
                {e.icon}
              </span>
              <span className="extension-text">
                <span className="extension-name">
                  {e.name}
                  <InfoTip label={`About ${e.name}`}>
                    {e.more}
                    {e.desktop ? " Desktop app only." : ""}
                  </InfoTip>
                </span>
                <span className="extension-short">{e.short}</span>
              </span>
              <Switch
                checked={enabled}
                disabled={!here || !status?.extensions}
                label={`${e.name}: ${enabled ? "on" : "off"}`}
                onChange={(next) => engine.send({ type: "set_extension", extension: e.id, on: next })}
              />
              {e.id === "assistants" && enabled && here && <AssistantSetup />}
            </li>
          );
        })}
      </ul>
    </>
  );
}

export function Settings() {
  const page = useSettingsPage();
  const show = useShow();
  const panelRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!page) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") settingsPage.set(null);
    };
    document.addEventListener("keydown", onKey);
    panelRef.current?.focus();
    return () => document.removeEventListener("keydown", onKey);
    // Focus the window when it opens, not on every page change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [page === null]);

  if (!page || !show) return null;
  return (
    <div
      className="dialog-backdrop"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) settingsPage.set(null);
      }}
    >
      <div className="dialog settings" role="dialog" aria-modal="true" aria-label="Settings" tabIndex={-1} ref={panelRef}>
        <nav className="settings-nav" aria-label="Settings pages">
          <h2>Settings</h2>
          {PAGES.map((p) => (
            <button
              key={p.id}
              type="button"
              className={page === p.id ? "selected" : ""}
              aria-current={page === p.id ? "page" : undefined}
              onClick={() => settingsPage.set(p.id)}
            >
              {p.icon}
              {p.name}
            </button>
          ))}
        </nav>
        <div className="settings-page">
          <div className="settings-head">
            <h2>{PAGES.find((p) => p.id === page)?.name}</h2>
            <button type="button" className="icon-button" aria-label="Close settings" onClick={() => settingsPage.set(null)}>
              <X size={16} />
            </button>
          </div>
          <div className="settings-body">
            {page === "general" && <General />}
            {page === "sound" && <Sound show={show} />}
            {page === "lights" && <Lights show={show} />}
            {page === "live" && <LivePage show={show} />}
            {page === "show" && <ShowFile show={show} />}
            {page === "extensions" && <Extensions />}
            {page === "about" && <About />}
          </div>
        </div>
      </div>
    </div>
  );
}
