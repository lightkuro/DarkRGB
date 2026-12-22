import { X } from "lucide-react";
import { useEffect, useRef } from "react";
import { DevicePanel } from "./components/DevicePanel";
import { FlashPrompt } from "./components/FlashPrompt";
import { LayerPanel } from "./components/LayerPanel";
import { Library } from "./components/Library";
import { LivePads } from "./components/LivePads";
import { ScenesBar } from "./components/ScenesBar";
import { Settings } from "./components/Settings";
import { Stage } from "./components/Stage";
import { TopBar } from "./components/TopBar";
import {
  engine,
  useConnected,
  useFull,
  useNeedsCode,
  useNewSimple,
  useShow,
  useStageMode,
  useStatus,
  useToasts,
  useView,
} from "./engine";
import { NewSimple } from "./components/NewSimple";
import { PairScreen } from "./components/PairScreen";
import { ShapeEditor } from "./components/ShapeEditor";
import { SceneManager } from "./components/ScenePanel";
import { Help } from "./components/Help";
import { TimelineView } from "./components/Timeline";
import { startSongPlayer } from "./songPlayer";
import { startMusicPlayer } from "./musicPlayer";
import { MusicPanel } from "./components/Music";
import { startKeys } from "./keys";
import { ContextMenuHost } from "./components/ContextMenu";
import { LightCards } from "./components/LightCards";
import { NowBar, PhoneHeader, PhoneSheets, SoundRow, TabBar, goTab, usePhone, usePhoneTab } from "./components/Phone";
import { PlayerBody } from "./components/Music";

function Toasts() {
  const toasts = useToasts();
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((toast) => (
        <div key={toast.id} className={`toast ${toast.kind}`}>
          <span>{toast.text}</span>
          <button type="button" aria-label="Dismiss" onClick={() => engine.dismissToast(toast.id)}>
            <X size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}

export function App() {
  const connected = useConnected();
  const needsCode = useNeedsCode();
  const show = useShow();
  const status = useStatus();
  const view = useView();
  const stageMode = useStageMode();
  const phone = usePhone();
  const tab = usePhoneTab();
  const full = useFull();
  const fresh = useNewSimple();
  useEffect(() => engine.connect(), []);
  useEffect(() => startKeys(), []);
  useEffect(() => startSongPlayer(), []);
  useEffect(() => startMusicPlayer(), []);

  const notice = status?.notice && (
    <div className="notice" role="alert">
      <span>{status.notice}</span>
      <button type="button" className="text-button" onClick={() => engine.send({ type: "dismiss_notice" })}>
        Dismiss
      </button>
    </div>
  );
  const overlays = (
    <>
      <Settings />
      <Library />
      <FlashPrompt />
      <ShapeEditor />
      <SceneManager />
      <Help />
      <Toasts />
      <ContextMenuHost />
      {needsCode && <PairScreen />}
      {!connected && !needsCode && (
        <div className="offline" role="alert">
          <div>
            <h1>{show ? "Lost the connection to the engine" : "Connecting to the engine…"}</h1>
            <p>
              {show
                ? "The lights keep whatever they last showed until it is back. Trying again every second."
                : "If this stays here, the darkRGB program is not running."}
            </p>
          </div>
        </div>
      )}
    </>
  );

  if (fresh) return <NewSimple notice={notice} overlays={overlays} />;

  if (phone) {
    return (
      <div className="app phone" data-layout={full ? "full" : "simple"} data-tab={tab}>
        <PhoneHeader />
        {notice}
        <PhonePage />
        <NowBar />
        <TabBar />
        <PhoneSheets />
        {overlays}
      </div>
    );
  }

  return (
    <div className="app">
      <TopBar />
      {notice}
      {view === "live" ? (
        <main className="workspace live">
          <Stage />
          <LivePads />
        </main>
      ) : view === "timeline" ? (
        <main className="workspace live">
          <Stage />
          <TimelineView />
        </main>
      ) : (
        <main className="workspace">
          <DevicePanel />
          {stageMode === "lights" ? <LightCards /> : <Stage />}
          <LayerPanel />
        </main>
      )}
      {/* In the live view the scenes are pads, so the bar would repeat them. */}
      {view === "edit" && <ScenesBar />}
      <MusicPanel />
      {overlays}
    </div>
  );
}

/** The page of the phone tab that is open. */
function PhonePage() {
  const tab = usePhoneTab();
  const full = useFull();
  const stageMode = useStageMode();
  // The Timeline is part of the full layout; a phone switched back to the
  // simple one goes to the pads instead.
  useEffect(() => {
    if (tab === "timeline" && !full) goTab("live");
  }, [tab, full]);
  // "See the lights one by one", chosen from an effect, shows them on the Lights page.
  const lastMode = useRef(stageMode);
  useEffect(() => {
    if (stageMode === "lights" && lastMode.current !== "lights" && tab !== "lights") goTab("lights");
    lastMode.current = stageMode;
  }, [stageMode, tab]);
  switch (tab) {
    case "scene":
      return (
        <main className="phone-page scene-page" key={tab}>
          <Stage phone="view" />
          <LayerPanel />
        </main>
      );
    case "lights":
      return (
        <main className="phone-page lights-page" key={tab}>
          {stageMode === "lights" ? <LightCards /> : <Stage phone="arrange" />}
          <DevicePanel />
        </main>
      );
    case "music":
      return (
        <main className="phone-page music-page" key={tab}>
          <section className="phone-music" aria-label="Music">
            <PlayerBody />
          </section>
        </main>
      );
    case "timeline":
      return (
        <main className="phone-page timeline-page" key={tab}>
          <Stage phone="view" />
          <TimelineView />
        </main>
      );
    default:
      return (
        <main className="phone-page live-page" key={tab}>
          <Stage phone="view" />
          <SoundRow />
          <LivePads />
        </main>
      );
  }
}
