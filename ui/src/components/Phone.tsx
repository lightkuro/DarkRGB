// The layout for a phone: a header with the show and the transport, the
// page of the chosen tab, a bar with what a show needs at any moment (the
// scene playing, the brightness, Next) and a tab bar. Menus open as sheets
// from the bottom, within reach of a thumb. The panels inside are the same
// ones the desktop layout uses, so nothing exists in one and not the other.

import {
  ArrowUpCircle,
  ChartGantt,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  CircleHelp,
  Ellipsis,
  FolderOpen,
  Layers,
  LayoutGrid,
  Lightbulb,
  ListMusic,
  Plus,
  Redo2,
  Settings as Gear,
  Shuffle,
  SkipBack,
  SkipForward,
  Sun,
  TriangleAlert,
  Undo2,
  Volume2,
  Wifi,
} from "lucide-react";
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import {
  Pref,
  Store,
  engine,
  fullPref,
  libraryOpen,
  perFrame,
  scenesInUse,
  settingsPage,
  useCurrentScene,
  useFull,
  useHello,
  useHistory,
  useLive,
  useShow,
  useStatus,
  viewPref,
  type NextWay,
  type View,
} from "../engine";
import { AudioControls, Tempo } from "./AudioMeter";
import { helpTopic } from "./Help";
import { SceneMenu } from "./ScenesBar";
import { NameButton, managingScenes } from "./ScenePanel";
import { NEXT_WAYS } from "./Settings";
import { TransportButtons } from "./TopBar";
import { Slider, Switch } from "./ui";

/** A window this narrow, or a phone on its side, gets the phone layout. */
const QUERY = "(max-width: 600px), (max-height: 500px) and (pointer: coarse)";
const media = typeof window !== "undefined" && window.matchMedia ? window.matchMedia(QUERY) : null;
const onMedia = (listener: () => void) => {
  media?.addEventListener("change", listener);
  return () => media?.removeEventListener("change", listener);
};
export const usePhone = () => useSyncExternalStore(onMedia, () => media?.matches ?? false);

export type PhoneTab = "live" | "scene" | "lights" | "music" | "timeline";
export const phoneTabPref = new Pref<PhoneTab>("darkrgb.phoneTab", "live");
export const usePhoneTab = () => useSyncExternalStore(phoneTabPref.subscribe, phoneTabPref.get);

/** The desktop view each tab matches, so a window that grows keeps its place. */
const VIEW_OF: Record<PhoneTab, View | null> = { live: "live", scene: "edit", lights: "edit", music: null, timeline: "timeline" };

export function goTab(tab: PhoneTab): void {
  phoneTabPref.set(tab);
  const view = VIEW_OF[tab];
  if (view) viewPref.set(view);
}

/** The sheet open over the page, if any. */
type SheetName = "more" | "scenes" | "sound";
const openSheet = new Store<SheetName | null>(null);
const useOpenSheet = () => useSyncExternalStore(openSheet.subscribe, openSheet.get);

const setBrightness = perFrame((brightness: number) => engine.quiet({ type: "set_master", brightness }));

/**
 * A panel that slides up from the bottom, over a dimmed page. Done, a tap
 * on the dimmed page, Escape, or pulling it down closes it.
 */
export function Sheet({
  title,
  onClose,
  children,
  className = "",
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  className?: string;
}) {
  const panel = useRef<HTMLDivElement>(null);
  const pull = useRef<{ y: number; id: number } | null>(null);
  const [offset, setOffset] = useState(0);
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [onClose]);
  useEffect(() => {
    panel.current?.focus();
  }, []);
  return (
    <div
      className="sheet-backdrop"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className={`sheet ${className}`}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        ref={panel}
        tabIndex={-1}
        style={offset > 0 ? { transform: `translateY(${offset}px)`, transition: "none" } : undefined}
      >
        <div
          className="sheet-head"
          onPointerDown={(e) => {
            if ((e.target as Element).closest("button")) return;
            pull.current = { y: e.clientY, id: e.pointerId };
            e.currentTarget.setPointerCapture(e.pointerId);
          }}
          onPointerMove={(e) => {
            if (pull.current?.id === e.pointerId) setOffset(Math.max(0, e.clientY - pull.current.y));
          }}
          onPointerUp={() => {
            pull.current = null;
            if (offset > 90) onClose();
            else setOffset(0);
          }}
          onPointerCancel={() => {
            pull.current = null;
            setOffset(0);
          }}
        >
          <span className="sheet-grabber" aria-hidden />
          <h2>{title}</h2>
          <button type="button" className="sheet-done" onClick={onClose}>
            Done
          </button>
        </div>
        <div className="sheet-body">{children}</div>
      </div>
    </div>
  );
}

/** A row in a grouped list: an icon, a name, what it is now, and where it goes. */
function Row({
  icon,
  label,
  value,
  onClick,
  tone,
}: {
  icon: ReactNode;
  label: string;
  value?: ReactNode;
  onClick: () => void;
  tone?: "danger" | "accent";
}) {
  return (
    <button type="button" className={`list-row ${tone ?? ""}`} onClick={onClick}>
      <span className="list-icon" aria-hidden>
        {icon}
      </span>
      <span className="list-label">{label}</span>
      {value !== undefined && <span className="list-value">{value}</span>}
      <ChevronRight size={16} className="list-chevron" aria-hidden />
    </button>
  );
}

/** The show's name, the transport, and the way to everything else. */
export function PhoneHeader() {
  const show = useShow();
  const status = useStatus();
  const failed = status?.audio?.state === "error";
  return (
    <header className="phone-head">
      <button
        type="button"
        className="phone-title"
        aria-haspopup="dialog"
        title="Your shows: open another, start a new one, rename"
        onClick={() => libraryOpen.set(true)}
      >
        <span className="phone-title-name">{show?.name ?? "darkRGB"}</span>
        <ChevronDown size={15} aria-hidden />
      </button>
      {show && <TransportButtons />}
      <button
        type="button"
        className={`phone-icon more ${failed ? "badged" : ""}`}
        aria-label={failed ? "More (there is a sound problem)" : "More"}
        aria-haspopup="dialog"
        onClick={() => openSheet.set("more")}
      >
        <Ellipsis size={21} />
      </button>
    </header>
  );
}

/** A dot that beats with the music, or a hollow one while nothing is heard. */
function BeatDot() {
  const dot = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    let frame = 0;
    const draw = () => {
      const a = engine.audio;
      if (dot.current) {
        dot.current.style.opacity = a.active ? String(0.3 + a.beat * 0.7) : "1";
        dot.current.classList.toggle("quiet", !a.active);
      }
      frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, []);
  return <span className="beat-dot now-dot" ref={dot} aria-hidden />;
}

/** The tempo heard and where the sound comes from: a tap for the sound settings. */
export function SoundRow() {
  const status = useStatus();
  const show = useShow();
  const tempo = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    let frame = 0;
    let last = "";
    const draw = () => {
      const a = engine.audio;
      const text = a.bpm > 0 ? `${Math.round(a.bpm)} BPM` : a.active ? "No steady beat" : "Silent";
      if (text !== last && tempo.current) {
        tempo.current.textContent = text;
        last = text;
      }
      frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, []);
  const audio = status?.audio;
  const failed = audio?.state === "error";
  const source =
    audio?.state === "running"
      ? show?.audio.source === "system"
        ? "System audio"
        : (audio.device ?? "Input")
      : failed
        ? "Sound problem"
        : "Starting";
  return (
    <button type="button" className={`sound-row ${failed ? "failed" : ""}`} onClick={() => openSheet.set("sound")}>
      {failed ? <TriangleAlert size={17} aria-hidden /> : <BeatDot />}
      <span className="sound-row-tempo" ref={tempo}>
        Silent
      </span>
      <span className="sound-row-source">{source}</span>
      <ChevronRight size={16} className="list-chevron" aria-hidden />
    </button>
  );
}

/** Always in reach: the scene playing (a tap for all of them), the brightness, and Next. */
export function NowBar() {
  const show = useShow();
  const live = useLive();
  const current = useCurrentScene();
  if (!show) return <div className="phone-now" />;
  const playing = live.blind ? (live.on_air_scene ?? null) : current;
  const scene = show.scenes.find((s) => s.id === playing);
  const auto = show.live.auto;
  const { brightness } = show.master;
  const label =
    show.scenes.length === 0 ? "Scenes" : auto.enabled && show.scenes.length > 1 ? "Autopilot" : "Scene";
  return (
    <div className="phone-now">
      <button type="button" className="now-scene" aria-haspopup="dialog" onClick={() => openSheet.set("scenes")}>
        <BeatDot />
        <span className="now-text">
          <span className="now-label">{label}</span>
          <strong>{scene?.name ?? (show.scenes.length === 0 ? "None saved yet" : "Changed")}</strong>
        </span>
        <ChevronUp size={15} className="now-chevron" aria-hidden />
      </button>
      <div className="now-bright" title={`Brightness ${Math.round(brightness * 100)}%`}>
        <Sun size={16} aria-hidden />
        <Slider bare label="Master brightness" min={0} max={1} step={0.01} value={brightness} onChange={setBrightness} />
      </div>
      <button
        type="button"
        className="now-next"
        aria-label="Next scene"
        disabled={show.scenes.length < 2}
        onClick={() => engine.send({ type: "perform", action: { type: "next_scene" } })}
      >
        <SkipForward size={20} />
      </button>
    </div>
  );
}

const TABS: { id: PhoneTab; name: string; icon: ReactNode; full?: boolean }[] = [
  { id: "live", name: "Live", icon: <LayoutGrid size={22} /> },
  { id: "scene", name: "Scene", icon: <Layers size={22} /> },
  { id: "lights", name: "Lights", icon: <Lightbulb size={22} /> },
  { id: "music", name: "Music", icon: <ListMusic size={22} /> },
  { id: "timeline", name: "Timeline", icon: <ChartGantt size={22} />, full: true },
];

export function TabBar() {
  const tab = usePhoneTab();
  const full = useFull();
  return (
    <nav className="phone-tabs" role="tablist" aria-label="Pages">
      {TABS.filter((t) => full || !t.full).map((t) => (
        <button
          key={t.id}
          type="button"
          role="tab"
          aria-selected={tab === t.id}
          className={tab === t.id ? "selected" : ""}
          onClick={() => goTab(t.id)}
        >
          {t.icon}
          <span>{t.name}</span>
        </button>
      ))}
    </nav>
  );
}

/** Every scene, a tap to play one, and how the next one is chosen. */
function ScenesSheet({ close }: { close: () => void }) {
  const show = useShow();
  const live = useLive();
  const current = useCurrentScene();
  const [options, setOptions] = useState<number | null>(null);
  if (!show) return null;
  const playing = live.blind ? (live.on_air_scene ?? null) : current;
  const scenes = scenesInUse(show);
  const sets = show.scene_sets ?? [];
  const auto = show.live.auto;
  const optionsScene = show.scenes.find((s) => s.id === options);
  return (
    <Sheet title="Scenes" onClose={close} className="scenes-sheet">
      {scenes.length === 0 ? (
        <p className="sheet-note">
          No scenes yet. Set up a look on the Scene page and save it as a scene, or add ready-made ones.
        </p>
      ) : (
        <div className="scene-tiles">
          {scenes.map((scene) => (
            <div
              key={scene.id}
              className={`scene-tile ${playing === scene.id ? "current" : ""} ${live.pending_scene === scene.id ? "waiting" : ""}`}
            >
              <button
                type="button"
                className="scene-tile-play"
                aria-pressed={playing === scene.id}
                onClick={() => {
                  engine.send({ type: "recall_scene", id: scene.id });
                  close();
                }}
              >
                <span className="scene-tile-name">{scene.name}</span>
                {playing === scene.id && <Check size={15} aria-label="Playing" />}
              </button>
              <button
                type="button"
                className="scene-tile-more"
                aria-label={`Options for ${scene.name}`}
                onPointerDown={(e) => e.stopPropagation()}
                onClick={() => setOptions(options === scene.id ? null : scene.id)}
              >
                <Ellipsis size={16} />
              </button>
            </div>
          ))}
        </div>
      )}
      {scenes.length > 1 && (
        <div className="list-group">
          <button
            type="button"
            className="list-row"
            onClick={() => engine.send({ type: "perform", action: { type: "prev_scene" } })}
          >
            <span className="list-icon" aria-hidden>
              <SkipBack size={17} />
            </span>
            <span className="list-label">Previous scene</span>
          </button>
          <div className="list-row static">
            <span className="list-icon" aria-hidden>
              <Shuffle size={17} />
            </span>
            <span className="list-label">
              Autopilot
              <span className="list-sub">A new scene every {auto.every_bars} bars, in time with the music</span>
            </span>
            <Switch checked={auto.enabled} label="Autopilot" onChange={(on) => engine.send({ type: "set_live", auto: on })} />
          </div>
          <label className="list-row static">
            <span className="list-icon" aria-hidden>
              <SkipForward size={17} />
            </span>
            <span className="list-label">Next goes to</span>
            <select
              className="list-select"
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
          {sets.length > 0 && (
            <label className="list-row static">
              <span className="list-icon" aria-hidden>
                <FolderOpen size={17} />
              </span>
              <span className="list-label">Set in use</span>
              <select
                className="list-select"
                value={show.live.scene_set ?? ""}
                onChange={(e) =>
                  engine.send({ type: "use_scene_set", id: e.target.value === "" ? null : Number(e.target.value) })
                }
              >
                <option value="">All scenes</option>
                {sets.map((set) => (
                  <option key={set.id} value={set.id}>
                    {set.name}
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>
      )}
      <div className="list-group">
        <NameButton
          label="Save what is playing as a scene"
          placeholder="Scene name"
          className="list-row"
          onName={(name) => engine.send({ type: "save_scene", name })}
        >
          <span className="list-icon" aria-hidden>
            <Plus size={17} />
          </span>
        </NameButton>
        <Row
          icon={<LayoutGrid size={17} />}
          label="Manage scenes"
          onClick={() => {
            close();
            managingScenes.set(true);
          }}
        />
      </div>
      {optionsScene && (
        <SceneMenu
          key={optionsScene.id}
          scene={optionsScene}
          left={0}
          close={() => setOptions(null)}
          playing={current === optionsScene.id}
        />
      )}
    </Sheet>
  );
}

/** Where the sound comes from, how strongly the lights follow it, and the beat. */
function SoundSheet({ close }: { close: () => void }) {
  return (
    <Sheet title="Sound" onClose={close} className="sound-sheet">
      <div className="sheet-form">
        <AudioControls />
        <Tempo />
      </div>
    </Sheet>
  );
}

/** Everything that is not needed every minute of a show. */
function MoreSheet({ close }: { close: () => void }) {
  const history = useHistory();
  const status = useStatus();
  const hello = useHello();
  const full = useFull();
  const here = status?.remote ? status.remote.local : true;
  const audio = status?.audio;
  const update = status?.update;
  const updating = here && update && ["available", "downloading", "installing"].includes(update.state);
  const go = (then: () => void) => () => {
    close();
    then();
  };
  return (
    <Sheet title="More" onClose={close} className="more-sheet">
      <div className="undo-row">
        <button type="button" className="undo-button" disabled={!history.undo} onClick={() => engine.send({ type: "undo" })}>
          <Undo2 size={18} /> Undo
        </button>
        <button type="button" className="undo-button" disabled={!history.redo} onClick={() => engine.send({ type: "redo" })}>
          <Redo2 size={18} /> Redo
        </button>
      </div>
      <div className="list-group">
        <Row icon={<FolderOpen size={17} />} label="Your shows" onClick={go(() => libraryOpen.set(true))} />
        <Row
          icon={audio?.state === "error" ? <TriangleAlert size={17} /> : <Volume2 size={17} />}
          label="Sound"
          tone={audio?.state === "error" ? "danger" : undefined}
          value={audio?.state === "running" ? (audio.device ?? "Listening") : audio?.state === "error" ? "A problem" : "Starting"}
          onClick={() => openSheet.set("sound")}
        />
        {here && status?.remote?.on && (
          <Row
            icon={<Wifi size={17} />}
            label="Other devices"
            value={`${status.remote.devices?.filter((d) => d.connected).length ?? 0} connected`}
            onClick={go(() => {
              settingsPage.set("general");
              setTimeout(() => document.getElementById("other-devices")?.scrollIntoView({ block: "start" }), 50);
            })}
          />
        )}
        <Row icon={<Gear size={17} />} label="Settings" onClick={go(() => settingsPage.set("general"))} />
        <Row icon={<CircleHelp size={17} />} label="Help" onClick={go(() => helpTopic.set("start"))} />
        {updating && (
          <Row
            icon={<ArrowUpCircle size={17} />}
            label={update.state === "available" ? `Update to ${update.latest}` : "Updating…"}
            tone="accent"
            onClick={go(() => settingsPage.set("about"))}
          />
        )}
      </div>
      <div className="list-group">
        <div className="list-row static layout-row">
          <span className="list-label">
            Layout
            <span className="list-sub">
              {full ? "Every control, and the Timeline." : "What most shows need. The rest is assumed."}
            </span>
          </span>
          <div className="segmented" role="radiogroup" aria-label="Layout">
            <button type="button" role="radio" aria-checked={!full} className={full ? "" : "selected"} onClick={() => fullPref.set(false)}>
              Simple
            </button>
            <button type="button" role="radio" aria-checked={full} className={full ? "selected" : ""} onClick={() => fullPref.set(true)}>
              Full
            </button>
          </div>
        </div>
      </div>
      {hello && (
        <button type="button" className="sheet-version" onClick={go(() => settingsPage.set("about"))}>
          darkRGB {hello.version}
        </button>
      )}
    </Sheet>
  );
}

/** Whichever sheet is open. */
export function PhoneSheets() {
  const sheet = useOpenSheet();
  const close = () => openSheet.set(null);
  if (sheet === "more") return <MoreSheet close={close} />;
  if (sheet === "scenes") return <ScenesSheet close={close} />;
  if (sheet === "sound") return <SoundSheet close={close} />;
  return null;
}
