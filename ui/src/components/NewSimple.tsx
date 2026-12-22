// NewSimple: an experimental layout, chosen in Settings, General. Four
// places (Scenes, Effects, Lights, Music), big type and few words. Anything
// longer waits behind an (i), and every rarely used control one tap away
// behind "All settings", so nothing the other layouts do is lost.

import {
  ChevronDown,
  CircleHelp,
  Copy,
  Grid3x3,
  Lightbulb,
  ListMusic,
  Minus,
  Pause,
  Pencil,
  Play,
  Plus,
  Power,
  Redo2,
  ScanLine,
  Settings as Gear,
  Shuffle,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  Sparkles,
  Square,
  Sun,
  Trash2,
  TriangleAlert,
  Undo2,
  LayoutGrid,
  X,
  Hand,
  Zap,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  engine,
  libraryOpen,
  nsPlacePref,
  openEffect,
  perFrame,
  scenesInUse,
  settingsPage,
  useCurrentScene,
  useExtension,
  useHello,
  useHistory,
  useLive,
  useNsPlace,
  useOpenEffect,
  useShow,
  useStageMode,
  useStatus,
  type Device,
  type Hello,
  type Layer,
  type NsPlace,
  type Scene,
  type Show,
} from "../engine";
import { openMenu, SEPARATOR } from "./ContextMenu";
import {
  AddByAddress,
  AddOpenRgb,
  AddPixels,
  AddSerial,
  AddVirtual,
  BrowserPageButton,
  DemoSwitch,
  DeviceSettings,
  FoundDevices,
  describe as describeLight,
  lightPage,
  statusOf,
  useFound,
} from "./DevicePanel";
import { EffectPicker, EffectThumb } from "./EffectTiles";
import { helpTopic } from "./Help";
import { LayerBody, ParamControl, SoundControls, swatch } from "./LayerPanel";
import { LightCards } from "./LightCards";
import { LivePads } from "./LivePads";
import { PlayerBody } from "./Music";
import { managingScenes } from "./ScenePanel";
import { Stage } from "./Stage";
import { TestPatterns } from "./TestPatterns";
import { ConfirmButton, InfoTip, Slider, Switch } from "./ui";

const PLACES: { id: NsPlace; name: string; icon: ReactNode }[] = [
  { id: "scenes", name: "Scenes", icon: <LayoutGrid size={22} /> },
  { id: "pads", name: "Pads", icon: <Zap size={22} /> },
  { id: "effects", name: "Effects", icon: <Sparkles size={22} /> },
  { id: "lights", name: "Lights", icon: <Lightbulb size={22} /> },
  { id: "music", name: "Music", icon: <ListMusic size={22} /> },
];

const setBrightness = perFrame((brightness: number) => engine.quiet({ type: "set_master", brightness }));
const strengthSenders = new Map<number, (opacity: number) => void>();
/** One sender a frame for each effect's strength slider. */
function setStrength(layer: number, opacity: number) {
  let send = strengthSenders.get(layer);
  if (!send) {
    send = perFrame((value: number) => engine.quiet({ type: "update_layer", id: layer, opacity: value }));
    strengthSenders.set(layer, send);
  }
  send(opacity);
}

/** The whole NewSimple layout. `overlays` are the dialogs every layout shares. */
export function NewSimple({ notice, overlays }: { notice: ReactNode; overlays: ReactNode }) {
  const show = useShow();
  const hello = useHello();
  const place = useNsPlace();
  return (
    <div className="app ns" data-place={place}>
      <Header />
      {notice}
      <div className="ns-body">
        <Nav place={place} />
        <main className="ns-main" key={place}>
          {show && hello ? (
            place === "pads" ? (
              <PadsPlace />
            ) : place === "effects" ? (
              <EffectsPlace show={show} hello={hello} />
            ) : place === "lights" ? (
              <LightsPlace show={show} />
            ) : place === "music" ? (
              <MusicPlace />
            ) : (
              <ScenesPlace show={show} hello={hello} />
            )
          ) : null}
        </main>
      </div>
      {overlays}
    </div>
  );
}

/* ------------------------------------------------------------- frame */

function Header() {
  const show = useShow();
  const history = useHistory();
  return (
    <header className="ns-header">
      <button type="button" className="ns-brand" onClick={() => libraryOpen.set(true)} title="Your shows">
        <span className="logo" aria-hidden />
        <span className="ns-show-name">{show?.name ?? "darkRGB"}</span>
        <ChevronDown size={16} aria-hidden />
      </button>
      <span className="ns-history">
        <button
          type="button"
          className="ns-icon"
          aria-label="Undo"
          title="Undo (Ctrl+Z)"
          disabled={!history.undo}
          onClick={() => engine.send({ type: "undo" })}
        >
          <Undo2 size={19} />
        </button>
        <button
          type="button"
          className="ns-icon"
          aria-label="Redo"
          title="Redo (Ctrl+Shift+Z)"
          disabled={!history.redo}
          onClick={() => engine.send({ type: "redo" })}
        >
          <Redo2 size={19} />
        </button>
      </span>
      <span className="ns-grow" />
      <SoundChip />
      <Transport />
      <button type="button" className="ns-icon ns-help" aria-label="Help" title="Help" onClick={() => helpTopic.set("start")}>
        <CircleHelp size={20} />
      </button>
      <button type="button" className="ns-icon" aria-label="Settings" title="Settings" onClick={() => settingsPage.set("general")}>
        <Gear size={20} />
      </button>
    </header>
  );
}

/** What is heard: the tempo, or that there is a problem. A tap opens the sound settings. */
function SoundChip() {
  const status = useStatus();
  const dot = useRef<HTMLSpanElement>(null);
  const text = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    let frame = 0;
    let last = "";
    const draw = () => {
      const a = engine.audio;
      if (dot.current) {
        dot.current.style.opacity = a.active ? String(0.35 + a.beat * 0.65) : "1";
        dot.current.classList.toggle("quiet", !a.active);
      }
      const said = a.bpm > 0 ? `${Math.round(a.bpm)} BPM` : a.active ? "Listening" : "Silent";
      if (said !== last && text.current) {
        text.current.textContent = said;
        last = said;
      }
      frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, []);
  const failed = status?.audio.state === "error";
  return (
    <button
      type="button"
      className={`ns-chip ns-sound ${failed ? "bad" : ""}`}
      title={failed ? (status?.audio.message ?? "Sound problem") : "Sound settings"}
      onClick={() => settingsPage.set("sound")}
    >
      {failed ? <TriangleAlert size={17} aria-hidden /> : <span className="ns-beat" ref={dot} aria-hidden />}
      <span ref={text} className={failed ? "ns-hidden" : ""}>
        Silent
      </span>
      {failed && <span>No sound</span>}
    </button>
  );
}

/** Play or pause, stop, and the lights' output. */
function Transport() {
  const live = useLive();
  const run = live.run;
  const playing = run === "playing";
  const set = (next: { run?: "playing" | "paused" | "stopped"; output?: boolean }) => engine.send({ type: "set_run", ...next });
  return (
    <div className="ns-transport" role="group" aria-label="Play, stop and output">
      <button
        type="button"
        className={`ns-play ${playing ? "on" : ""}`}
        aria-label={playing ? "Pause" : "Play"}
        title={playing ? "Pause: hold the picture" : "Play"}
        onClick={() => set({ run: playing ? "paused" : "playing" })}
      >
        {playing ? <Pause size={18} /> : <Play size={18} />}
        <span>{playing ? "Pause" : run === "paused" ? "Resume" : "Play"}</span>
      </button>
      <button
        type="button"
        className={`ns-round ${run === "stopped" ? "on" : ""}`}
        aria-label="Stop"
        aria-pressed={run === "stopped"}
        title={run === "stopped" ? "Stopped: the lights are dark" : "Stop: dark, and the effects stop"}
        onClick={() => set({ run: run === "stopped" ? "playing" : "stopped" })}
      >
        <Square size={15} />
      </button>
      <button
        type="button"
        className={`ns-round ${live.output ? "" : "warn"}`}
        aria-label="Output"
        aria-pressed={live.output}
        title={live.output ? "Output on. Off sends the lights black." : "Output off: the lights are sent black"}
        onClick={() => set({ output: !live.output })}
      >
        <Power size={17} />
      </button>
    </div>
  );
}

function Nav({ place }: { place: NsPlace }) {
  return (
    <nav className="ns-nav" aria-label="Places">
      {PLACES.map((p) => (
        <button
          key={p.id}
          type="button"
          className={place === p.id ? "on" : ""}
          aria-current={place === p.id ? "page" : undefined}
          onClick={() => nsPlacePref.set(p.id)}
        >
          {p.icon}
          <span>{p.name}</span>
        </button>
      ))}
    </nav>
  );
}

/**
 * A panel over the page: from the right on a wide screen, from the bottom
 * on a phone. Escape or the backdrop closes it.
 */
function Panel({ title, onClose, children, wide }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", key);
    box.current?.focus();
    return () => window.removeEventListener("keydown", key);
  }, [onClose]);
  return (
    <div
      className="ns-backdrop"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className={`ns-panel ${wide ? "wide" : ""}`} role="dialog" aria-modal="true" aria-label={title} tabIndex={-1} ref={box}>
        <div className="ns-panel-head">
          <h2>{title}</h2>
          <button type="button" className="ns-icon" aria-label="Close" onClick={onClose}>
            <X size={20} />
          </button>
        </div>
        <div className="ns-panel-body">{children}</div>
      </div>
    </div>
  );
}

function SectionHead({ title, info, children }: { title: string; info?: ReactNode; children?: ReactNode }) {
  return (
    <div className="ns-section-head">
      <h2>
        {title}
        {info && <InfoTip label={`About ${title.toLowerCase()}`}>{info}</InfoTip>}
      </h2>
      {children && <div className="ns-head-actions">{children}</div>}
    </div>
  );
}

/**
 * The lights as they look now, in a rounded frame. Where lights are
 * arranged, it can also show a card for each light instead.
 */
function Preview({ arrange }: { arrange?: boolean }) {
  const mode = useStageMode();
  if (arrange && mode === "lights") {
    return (
      <div className="ns-stage cards">
        <LightCards />
      </div>
    );
  }
  return (
    <div className={`ns-stage ${arrange ? "arrange" : ""}`}>
      <Stage phone={arrange ? "arrange" : "view"} />
    </div>
  );
}

function Brightness({ show }: { show: Show }) {
  const { brightness } = show.master;
  return (
    <div className="ns-bright">
      <Sun size={20} aria-hidden />
      <div className="ns-bright-slider">
        <Slider bare label="Brightness" min={0} max={1} step={0.01} value={brightness} onChange={setBrightness} />
      </div>
      <output>{Math.round(brightness * 100)}%</output>
    </div>
  );
}

/* ------------------------------------------------------------ scenes */

/** A scene's colours, from its first effect that is on. */
function sceneSwatch(scene: Scene, hello: Hello): string {
  const layer = scene.layers.find((l) => l.enabled) ?? scene.layers[0];
  if (!layer) return "var(--raised-2)";
  return swatch(layer, hello.effects.find((e) => e.id === layer.effect), hello);
}

/** Changing scene while one is being changed out of sight: say so, and offer the way out. */
function EditingBanner({ show }: { show: Show }) {
  const live = useLive();
  if (!live.blind) return null;
  const editing = show.scenes.find((s) => s.id === live.editing);
  return (
    <div className="ns-banner">
      <span>
        Changing <strong>{editing?.name ?? "a scene"}</strong> out of sight
        <InfoTip>The lights play on as they were. The preview shows what you are changing.</InfoTip>
      </span>
      <span className="ns-grow" />
      <button type="button" className="ns-pill" onClick={() => engine.send({ type: "finish_edit", play: false })}>
        Done
      </button>
      <button type="button" className="ns-pill accent" onClick={() => engine.send({ type: "finish_edit", play: true })}>
        <Play size={16} /> Show it
      </button>
    </div>
  );
}

function ScenesPlace({ show, hello }: { show: Show; hello: Hello }) {
  const live = useLive();
  const current = useCurrentScene();
  const playing = live.blind ? (live.on_air_scene ?? null) : current;
  const scenes = scenesInUse(show);
  const [naming, setNaming] = useState<string | null>(null);
  const save = () => {
    const name = (naming ?? "").trim() || `Scene ${show.scenes.length + 1}`;
    engine.send({ type: "save_scene", name });
    setNaming(null);
  };
  return (
    <div className="ns-page ns-scenes-page">
      <EditingBanner show={show} />
      <div className="ns-top">
        <Preview />
        <div className="ns-top-side">
          <Brightness show={show} />
          <Tempo />
          <Autopilot show={show} />
        </div>
      </div>
      <section className="ns-section">
        <SectionHead
          title="Scenes"
          info="A scene is a saved look: its effects and their settings. Tap one to play it. Number keys play the first ten."
        >
          <button
            type="button"
            className="ns-pill icon"
            aria-label="Previous scene"
            disabled={scenes.length < 2}
            onClick={() => engine.send({ type: "perform", action: { type: "prev_scene" } })}
          >
            <SkipBack size={18} />
          </button>
          <button
            type="button"
            className="ns-pill"
            disabled={scenes.length < 2}
            onClick={() => engine.send({ type: "perform", action: { type: "next_scene" } })}
          >
            <SkipForward size={18} /> Next
          </button>
          <button type="button" className="ns-pill icon" aria-label="Manage scenes" title="Manage scenes" onClick={() => managingScenes.set(true)}>
            <SlidersHorizontal size={18} />
          </button>
        </SectionHead>
        {show.scenes.length === 0 ? (
          <div className="ns-empty">
            <Sparkles size={28} aria-hidden />
            <h3>No scenes yet</h3>
            <div className="ns-empty-actions">
              <button type="button" className="ns-button accent" onClick={() => engine.send({ type: "add_looks" })}>
                Add starter scenes
              </button>
              <button type="button" className="ns-button" onClick={() => setNaming("")}>
                Save what's playing
              </button>
            </div>
          </div>
        ) : (
          <div className="ns-scene-grid">
            {scenes.map((scene) => (
              <SceneTile
                key={scene.id}
                scene={scene}
                hello={hello}
                playing={scene.id === playing}
                waiting={scene.id === live.pending_scene}
                changed={scene.id === live.last_scene && playing !== scene.id && !live.blind}
              />
            ))}
            <button type="button" className="ns-scene ns-scene-add" onClick={() => setNaming("")}>
              <Plus size={24} aria-hidden />
              <span className="ns-scene-name">Save as scene</span>
            </button>
          </div>
        )}
      </section>
      {naming !== null && (
        <Panel title="Save as scene" onClose={() => setNaming(null)}>
          <form
            className="ns-form"
            onSubmit={(e) => {
              e.preventDefault();
              save();
            }}
          >
            <label className="ns-field">
              <span>Name</span>
              <input
                autoFocus
                value={naming}
                placeholder={`Scene ${show.scenes.length + 1}`}
                onChange={(e) => setNaming(e.target.value)}
              />
            </label>
            <button type="submit" className="ns-button accent">
              Save
            </button>
          </form>
        </Panel>
      )}
    </div>
  );
}

function SceneTile({
  scene,
  hello,
  playing,
  waiting,
  changed,
}: {
  scene: Scene;
  hello: Hello;
  playing: boolean;
  waiting: boolean;
  changed: boolean;
}) {
  const menu = (e: React.MouseEvent) =>
    openMenu(
      e,
      [
        { label: "Play it", icon: <Play size={14} />, action: () => engine.send({ type: "recall_scene", id: scene.id }) },
        {
          label: "Save what's playing into it",
          icon: <Copy size={14} />,
          action: () => engine.send({ type: "update_scene", id: scene.id }),
        },
        { label: "Change it out of sight", icon: <Pencil size={14} />, action: () => engine.send({ type: "edit_scene", id: scene.id }) },
        { label: "Manage scenes…", icon: <SlidersHorizontal size={14} />, action: () => managingScenes.set(true) },
        SEPARATOR,
        { label: "Delete it", icon: <Trash2 size={14} />, danger: true, action: () => engine.send({ type: "delete_scene", id: scene.id }) },
      ],
      scene.name,
    );
  return (
    <button
      type="button"
      className={`ns-scene ${playing ? "on" : ""} ${waiting ? "waiting" : ""}`}
      aria-pressed={playing}
      onClick={() => engine.send({ type: "recall_scene", id: scene.id })}
      onContextMenu={menu}
    >
      <span className="ns-scene-swatch" style={{ background: sceneSwatch(scene, hello) }} aria-hidden />
      <span className="ns-scene-name">{scene.name}</span>
      {playing && <span className="ns-badge">Playing</span>}
      {changed && <span className="ns-badge quiet">Changed</span>}
      {waiting && <span className="ns-badge quiet">Next beat</span>}
    </button>
  );
}

/** Changing scene by itself, in time with the music. */
function Autopilot({ show }: { show: Show }) {
  const auto = show.live.auto;
  const few = show.scenes.length < 2;
  return (
    <div className="ns-auto">
      <span className="ns-auto-text">
        <span className="ns-auto-name">
          Autopilot
          <InfoTip label="About autopilot">
            Changes scene by itself, every {auto.every_bars} bars{auto.on_drops ? " and on drops" : ""}. More choices are in
            Settings, Live.
          </InfoTip>
        </span>
        <span className="ns-auto-sub">{few ? "Needs two scenes" : auto.enabled ? `Every ${auto.every_bars} bars` : "Off"}</span>
      </span>
      <Switch
        checked={auto.enabled}
        disabled={few && !auto.enabled}
        label={auto.enabled ? "Turn autopilot off" : "Turn autopilot on"}
        onChange={(on) => engine.send({ type: "set_live", auto: on })}
      />
    </div>
  );
}

/** The tempo heard, and tapping one in by hand. */
function Tempo() {
  const live = useLive();
  const out = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    let frame = 0;
    let last = "";
    const draw = () => {
      const bpm = engine.audio.bpm;
      const said = bpm > 0 ? String(Math.round(bpm)) : "—";
      if (said !== last && out.current) {
        out.current.textContent = said;
        out.current.classList.toggle("none", bpm <= 0);
        last = said;
      }
      frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, []);
  const tapped = live.tapped_bpm > 0;
  return (
    <div className="ns-tempo">
      <div className="ns-tempo-read">
        <span className="ns-tempo-number none" ref={out}>
          —
        </span>
        <span className="ns-tempo-unit">
          BPM
          <InfoTip label="About the tempo">
            Found in the music by itself. Tap along to set it by hand; Follow music goes back.
          </InfoTip>
        </span>
      </div>
      <div className="ns-tempo-buttons">
        <button type="button" className="ns-button big" onPointerDown={() => engine.send({ type: "tap" })}>
          <Hand size={18} aria-hidden /> Tap
        </button>
        {tapped && (
          <button type="button" className="ns-button" onClick={() => engine.send({ type: "auto_tempo" })}>
            Follow music
          </button>
        )}
      </div>
    </div>
  );
}

/* -------------------------------------------------------------- pads */

/** Pads to play by hand (flash, strobe, scenes, effects), the faders, and Customize. */
function PadsPlace() {
  return (
    <div className="ns-page ns-pads-page">
      <Preview />
      <section className="ns-section">
        <SectionHead
          title="Pads"
          info="Press a pad to play it; some act only while held. Customize adds pads and sets what each does."
        />
        <LivePads />
      </section>
    </div>
  );
}

/* ----------------------------------------------------------- effects */

function EffectsPlace({ show, hello }: { show: Show; hello: Hello }) {
  const open = useOpenEffect();
  const layers = show.layers;
  const selected = layers.find((l) => l.id === open) ?? layers[0];
  const [adding, setAdding] = useState(false);
  return (
    <div className="ns-page ns-effects-page">
      <EditingBanner show={show} />
      <div className="ns-split">
        <div className="ns-split-side">
          <Preview />
          <section className="ns-section">
            <SectionHead title="Effects" info="What the lights play now. Effects higher in the list are drawn over lower ones.">
              <button type="button" className="ns-pill accent" onClick={() => setAdding(true)}>
                <Plus size={18} /> Add
              </button>
            </SectionHead>
            {layers.length === 0 ? (
              <div className="ns-empty small">
                <h3>Nothing playing</h3>
                <button type="button" className="ns-button accent" onClick={() => setAdding(true)}>
                  Add an effect
                </button>
              </div>
            ) : (
              <ul className="ns-layer-list">
                {layers.map((layer) => (
                  <LayerItem key={layer.id} layer={layer} hello={hello} on={layer.id === selected?.id} />
                ))}
              </ul>
            )}
          </section>
        </div>
        {selected && <EffectEditor key={selected.id} layer={selected} show={show} hello={hello} />}
      </div>
      {adding && (
        <Panel title="Add an effect" onClose={() => setAdding(false)} wide>
          <EffectPicker
            onPick={(effect) => {
              engine.send({ type: "add_layer", effect });
              setAdding(false);
            }}
            onUse={(id) => {
              engine.send({ type: "use_pattern", id });
              setAdding(false);
            }}
          />
        </Panel>
      )}
    </div>
  );
}

function LayerItem({ layer, hello, on }: { layer: Layer; hello: Hello; on: boolean }) {
  const effect = hello.effects.find((e) => e.id === layer.effect);
  const name = layer.name ?? effect?.name ?? layer.effect;
  return (
    <li className={`ns-layer ${on ? "on" : ""} ${layer.enabled ? "" : "off"}`}>
      <button type="button" className="ns-layer-main" aria-pressed={on} onClick={() => openEffect.set(layer.id)}>
        <EffectThumb effect={layer.effect} playing={layer.enabled} className="ns-layer-thumb" />
        <span className="ns-layer-text">
          <span className="ns-layer-name">{name}</span>
          <span className="ns-layer-colours" style={{ background: swatch(layer, effect, hello) }} aria-hidden />
        </span>
      </button>
      <Switch
        checked={layer.enabled}
        label={layer.enabled ? `Turn ${name} off` : `Turn ${name} on`}
        onChange={(enabled) => engine.send({ type: "update_layer", id: layer.id, enabled })}
      />
    </li>
  );
}

function EffectEditor({ layer, show, hello }: { layer: Layer; show: Show; hello: Hello }) {
  const effect = hello.effects.find((e) => e.id === layer.effect);
  const name = layer.name ?? effect?.name ?? layer.effect;
  const [picking, setPicking] = useState(false);
  const [all, setAll] = useState(false);
  const basic = useMemo(() => (effect?.params ?? []).filter((p) => !p.advanced && p.kind !== "words"), [effect]);
  const hears = effect?.audio || layer.sound.pulse > 0;
  return (
    <section className="ns-card ns-editor" aria-label={`${name} settings`}>
      <div className="ns-editor-head">
        <EffectThumb effect={layer.effect} playing={layer.enabled} className="ns-editor-thumb" />
        <div className="ns-editor-title">
          <h2>{name}</h2>
          {effect && <InfoTip label={`About ${effect.name}`}>{effect.description}</InfoTip>}
        </div>
        <button type="button" className="ns-pill" onClick={() => setPicking(true)}>
          <Shuffle size={17} /> Change
        </button>
      </div>
      {!effect && <p className="ns-callout">Not in this version of darkRGB.</p>}
      <div className="ns-controls">
        {basic.map((spec) => (
          <ParamControl key={spec.id} layer={layer} spec={spec} full={false} />
        ))}
        {hears && <SoundControls layer={layer} hello={hello} advanced={false} />}
        <Slider
          label="Strength"
          min={0}
          max={1}
          value={layer.opacity}
          format={(v) => `${Math.round(v * 100)}%`}
          onChange={(v) => setStrength(layer.id, v)}
        />
      </div>
      <div className="ns-editor-foot">
        <button type="button" className="ns-pill" onClick={() => setAll(true)}>
          <SlidersHorizontal size={17} /> All settings
        </button>
        <button type="button" className="ns-pill" onClick={() => engine.send({ type: "duplicate_layer", id: layer.id })}>
          <Copy size={17} /> Copy
        </button>
        <span className="ns-grow" />
        <ConfirmButton
          label="Remove this effect"
          confirmLabel="Remove?"
          className="ns-pill danger"
          onConfirm={() => engine.send({ type: "remove_layer", id: layer.id })}
        >
          <Trash2 size={17} /> Remove
        </ConfirmButton>
      </div>
      {picking && (
        <Panel title="Choose an effect" onClose={() => setPicking(false)} wide>
          <EffectPicker
            current={layer.effect}
            onPick={(id) => {
              setPicking(false);
              if (id !== layer.effect) engine.send({ type: "update_layer", id: layer.id, effect: id });
            }}
          />
        </Panel>
      )}
      {all && (
        <Panel title={name} onClose={() => setAll(false)}>
          <div className="ns-full-body">
            <LayerBody layer={layer} effect={effect} show={show} hello={hello} advanced />
          </div>
        </Panel>
      )}
    </section>
  );
}

/* ------------------------------------------------------------ lights */

/** One word for how a light is doing; the whole story is behind its (i). */
const STATUS_WORD: Record<string, string> = {
  ok: "Sending",
  off: "Off",
  bad: "Not reached",
  wait: "Starting",
  virtual: "Preview only",
};

function LightsPlace({ show }: { show: Show }) {
  const status = useStatus();
  const live = useLive();
  const found = useFound();
  const testsOn = useExtension("test_patterns");
  const [editing, setEditing] = useState<number | null>(null);
  const [adding, setAdding] = useState(false);
  const [testing, setTesting] = useState(false);
  const device = show.devices.find((d) => d.id === editing);
  useEffect(() => {
    if (editing !== null && !device) setEditing(null);
  }, [editing, device]);
  const stats = (id: number) => status?.render.devices[String(id)];
  return (
    <div className="ns-page ns-lights-page">
      <Preview arrange />
      <section className="ns-section">
        <SectionHead
          title="Lights"
          info="Tap a light for its settings. The switch pauses sending to it; the globe opens its WLED page."
        >
          {testsOn && show.fixtures.length > 0 && (
            <button type="button" className={`ns-pill ${live.test ? "accent" : ""}`} onClick={() => setTesting(true)}>
              <ScanLine size={17} /> Test
            </button>
          )}
          <span className="ns-send">
            <span>Send</span>
            <Switch
              checked={!live.disconnected}
              label={live.disconnected ? "Send to the lights again" : "Stop sending to every light"}
              onChange={(connected) => engine.send({ type: "set_run", connected })}
            />
            <InfoTip label="About sending">Off, darkRGB sends nothing at all and each light shows its own.</InfoTip>
          </span>
        </SectionHead>
        {found.length > 0 && (
          <button type="button" className="ns-found" onClick={() => setAdding(true)}>
            <Sparkles size={18} aria-hidden />
            {found.length === 1 ? "A new light was found" : `${found.length} new lights were found`}
            <span className="ns-grow" />
            <span className="ns-found-go">Add</span>
          </button>
        )}
        <div className="ns-light-grid">
          {show.devices.map((d) => (
            <LightCard key={d.id} device={d} show={show} onOpen={() => setEditing(d.id)} />
          ))}
          <button type="button" className="ns-light ns-light-add" onClick={() => setAdding(true)}>
            <Plus size={26} aria-hidden />
            <span>Add a light</span>
          </button>
        </div>
      </section>
      {device && (
        <Panel title={device.name} onClose={() => setEditing(null)}>
          <div className="ns-full-body">
            <DeviceSettings device={device} show={show} stats={stats(device.id)} />
          </div>
        </Panel>
      )}
      {adding && (
        <Panel title="Add a light" onClose={() => setAdding(false)}>
          <AddLight />
        </Panel>
      )}
      {testing && (
        <Panel title="Test patterns" onClose={() => setTesting(false)}>
          <div className="ns-full-body">
            <TestPatterns startOpen />
          </div>
        </Panel>
      )}
    </div>
  );
}

function LightCard({ device, show, onOpen }: { device: Device; show: Show; onOpen: () => void }) {
  const stats = useStatus()?.render.devices[String(device.id)];
  const openrgbOn = useExtension("openrgb");
  const serialOn = useExtension("serial");
  const kindOff = (device.kind === "openrgb" && !openrgbOn) || (device.kind === "serial" && !serialOn);
  const state = statusOf(device, stats, kindOff);
  const matrix = show.fixtures.some((f) => f.device === device.id && f.shape.type === "matrix");
  const virtual = device.kind === "virtual";
  return (
    <div className={`ns-light ${state.tone}`}>
      <button type="button" className="ns-light-main" onClick={onOpen} title="Its settings">
        <span className="ns-light-icon" aria-hidden>
          {matrix ? <Grid3x3 size={22} /> : <Minus size={22} />}
        </span>
        <span className="ns-light-text">
          <span className="ns-light-name">{device.name}</span>
          <span className="ns-light-sub">{describeLight(show.fixtures, device).replace(" matrix", "")}</span>
        </span>
      </button>
      <div className="ns-light-foot">
        <span className={`ns-status ${state.tone}`}>
          <span className="ns-status-dot" aria-hidden />
          {STATUS_WORD[state.tone] ?? state.text}
          {state.text !== STATUS_WORD[state.tone] && <InfoTip label="What this means">{state.text}</InfoTip>}
        </span>
        <span className="ns-grow" />
        {lightPage(device) && <BrowserPageButton device={device} />}
        {!virtual && (
          <Switch
            checked={device.enabled}
            label={device.enabled ? "Pause sending to this light" : "Send to this light"}
            onChange={(enabled) => engine.send({ type: "update_device", id: device.id, enabled })}
          />
        )}
      </div>
    </div>
  );
}

function AddLight() {
  const found = useFound();
  const discoveryOn = useExtension("discovery");
  const openrgbOn = useExtension("openrgb");
  const serialOn = useExtension("serial");
  const [more, setMore] = useState(false);
  return (
    <div className="ns-add ns-full-body">
      <h3>
        Found on the network
        <InfoTip>WLED lights on this network show up here by themselves. Not listed? Type its address below.</InfoTip>
      </h3>
      {found.length > 0 ? (
        <FoundDevices />
      ) : (
        <p className="ns-quiet">{discoveryOn ? "Looking…" : "Finding is off in Extensions."}</p>
      )}
      <h3>By address</h3>
      <AddByAddress />
      <button type="button" className="ns-disclose" aria-expanded={more} onClick={() => setMore(!more)}>
        Other kinds
        <ChevronDown size={18} aria-hidden />
      </button>
      {more && (
        <div className="ns-more">
          <AddPixels />
          {openrgbOn && <AddOpenRgb />}
          {serialOn && <AddSerial />}
          <AddVirtual />
          <DemoSwitch />
        </div>
      )}
    </div>
  );
}

/* ------------------------------------------------------------- music */

function MusicPlace() {
  return (
    <div className="ns-page ns-music-page">
      <section className="ns-card ns-music">
        <PlayerBody />
      </section>
    </div>
  );
}
