import { ArrowUpCircle, ChevronDown, Monitor, Music, Pause, Pencil, Play, Power, Redo2, Settings as Gear, Square, Sun, Undo2, Wifi } from "lucide-react";
import { useSyncExternalStore } from "react";
import { screenShare, stopSharing } from "../screenShare";
import { MusicButton } from "./Music";
import { HelpButton } from "./Help";
import { engine, libraryOpen, perFrame, settingsPage, useHistory, useLive, useShow, useStatus, useView, viewPref } from "../engine";
import { AudioMeter } from "./AudioMeter";
import { Keycap, useBinding } from "./Keys";
import { Slider } from "./ui";

const setBrightness = perFrame((brightness: number) => engine.quiet({ type: "set_master", brightness }));

/** The show's name. A click opens the list of shows, where it can be renamed. */
function ShowName({ name }: { name: string }) {
  return (
    <button
      type="button"
      className="show-name"
      title="Your shows: open another, start a new one, rename, copy"
      aria-haspopup="dialog"
      onClick={() => libraryOpen.set(true)}
    >
      <span>{name}</span>
      <ChevronDown size={13} aria-hidden />
    </button>
  );
}

/** Switches between building the show and performing it. */
function ViewSwitch() {
  const view = useView();
  return (
    <div className="segmented view-switch" role="radiogroup" aria-label="View">
      <button
        type="button"
        role="radio"
        aria-checked={view === "edit"}
        className={view === "edit" ? "selected" : ""}
        title="Build the show: lights, effects and their settings"
        onClick={() => viewPref.set("edit")}
      >
        <Pencil size={13} /> Edit
      </button>
      <button
        type="button"
        role="radio"
        aria-checked={view === "live"}
        className={view === "live" ? "selected" : ""}
        title="Perform: a big stage and pads for everything that has a key"
        onClick={() => viewPref.set("live")}
      >
        <Play size={13} /> Live
      </button>
      <button
        type="button"
        role="radio"
        aria-checked={view === "timeline"}
        className={view === "timeline" ? "selected" : ""}
        title="Lay the show out in time, against a song"
        onClick={() => viewPref.set("timeline")}
      >
        <Music size={13} /> Timeline
      </button>
    </div>
  );
}

export function TopBar() {
  const show = useShow();
  const history = useHistory();
  if (!show) return <header className="topbar" />;
  const { brightness } = show.master;
  return (
    <header className="topbar">
      <div className="brand">
        <span className="logo" aria-hidden>
          <i />
          <i />
          <i />
        </span>
        <span className="brand-name">darkRGB</span>
        <ShowName name={show.name} />
        <span className="history">
          <button
            type="button"
            className="icon-button"
            aria-label="Undo"
            title="Undo the last change (Ctrl+Z)"
            disabled={!history.undo}
            onClick={() => engine.send({ type: "undo" })}
          >
            <Undo2 size={15} />
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="Redo"
            title="Redo (Ctrl+Shift+Z)"
            disabled={!history.redo}
            onClick={() => engine.send({ type: "redo" })}
          >
            <Redo2 size={15} />
          </button>
        </span>
      </div>

      <ViewSwitch />
      <AudioMeter />

      <div className="master">
        <Sun size={16} aria-hidden />
        <div className="master-slider">
          <Slider
            bare
            label="Master brightness"
            min={0}
            max={1}
            step={0.01}
            value={brightness}
            onChange={setBrightness}
          />
        </div>
        <span className="master-value">{Math.round(brightness * 100)}%</span>
        <SharingScreen />
        <NetworkChip />
        <UpdateButton />
        <MusicButton />
        <TransportButtons />
        <HelpButton />
        <button
          type="button"
          className="icon-button settings-button"
          aria-label="Settings"
          title="Settings"
          onClick={() => settingsPage.set("general")}
        >
          <Gear size={17} />
        </button>
      </div>
    </header>
  );
}

/**
 * Play, pause and stop the show, and switch the lights' output. darkRGB
 * starts stopped: nothing lights up until Play.
 */
export function TransportButtons() {
  const live = useLive();
  const stopKey = useBinding({ type: "stop" });
  const pauseKey = useBinding({ type: "pause" });
  const outputKey = useBinding({ type: "output" });
  const run = live.run;
  const set = (next: { run?: "playing" | "paused" | "stopped"; output?: boolean }) => engine.send({ type: "set_run", ...next });
  const playing = run === "playing";
  return (
    <div className={`transport-buttons run-${run}`} role="group" aria-label="Play, pause, stop and output">
      <button
        type="button"
        className={`transport-play ${playing ? "" : "ready"}`}
        aria-label={playing ? "Pause" : run === "paused" ? "Play on" : "Play"}
        title={
          playing
            ? "Pause: the lights hold the picture they show"
            : run === "paused"
              ? "Play on from where it paused"
              : "Play: start the lights"
        }
        onClick={() => set({ run: playing ? "paused" : "playing" })}
      >
        {playing ? <Pause size={15} /> : <Play size={15} />}
        <span className="transport-label">{playing ? "Pause" : "Play"}</span>
        {playing && pauseKey && <Keycap binding={pauseKey} />}
      </button>
      <button
        type="button"
        className={`transport-stop ${run === "stopped" ? "on" : ""}`}
        aria-label="Stop"
        aria-pressed={run === "stopped"}
        title={run === "stopped" ? "Stopped: the lights are dark" : "Stop: the effects stop and the lights go dark"}
        onClick={() => set({ run: run === "stopped" ? "playing" : "stopped" })}
      >
        <Square size={13} />
        {stopKey && <Keycap binding={stopKey} />}
      </button>
      <button
        type="button"
        className={`transport-output ${live.output ? "" : "off"}`}
        aria-label="Output"
        aria-pressed={live.output}
        title={
          live.output
            ? "Output is on. Click to send the lights black while the preview plays on."
            : "Output is off: the lights are sent black. Click to turn it on."
        }
        onClick={() => set({ output: !live.output })}
      >
        <Power size={15} />
        {outputKey && <Keycap binding={outputKey} />}
      </button>
    </div>
  );
}

/** While other devices are let in, says so, so it is never left on unnoticed.
 * A click opens the Settings section that controls it. */
function NetworkChip() {
  const remote = useStatus()?.remote;
  if (!remote?.on) return null;
  const connected = remote.devices?.filter((d) => d.connected).length ?? 0;
  const where = remote.addresses?.[0] ? ` at http://${remote.addresses[0]}:${remote.port}` : "";
  return (
    <button
      type="button"
      className="network-chip"
      title={`Other devices on this network can open darkRGB${where}. Click for the code and the devices.`}
      onClick={() => {
        settingsPage.set("general");
        setTimeout(() => document.getElementById("other-devices")?.scrollIntoView({ block: "start" }), 50);
      }}
    >
      <Wifi size={14} aria-hidden />
      <span className="network-chip-label">On the network</span>
      {connected > 0 && <span className="network-chip-count">{connected}</span>}
    </button>
  );
}

/** While this window shares the screen, a way to stop it from anywhere. */
function SharingScreen() {
  const share = useSyncExternalStore(screenShare.subscribe, screenShare.get);
  if (!share.on) return null;
  return (
    <button
      type="button"
      className="icon-button sharing-screen"
      aria-label="Stop sharing the screen"
      title={`Sharing ${share.label} for the Screen colours effect. Click to stop.`}
      onClick={stopSharing}
    >
      <Monitor size={16} aria-hidden />
    </button>
  );
}

/** Shown when a newer version of darkRGB is out: opens the About page to update. */
function UpdateButton() {
  const status = useStatus();
  const update = status?.update;
  const here = status?.remote ? status.remote.local : true;
  if (!here || !update || !["available", "downloading", "installing"].includes(update.state)) return null;
  return (
    <button
      type="button"
      className="update-button"
      title={`darkRGB ${update.latest} is out. Click to see what is new and update.`}
      onClick={() => settingsPage.set("about")}
    >
      <ArrowUpCircle size={14} aria-hidden /> {update.state === "available" ? `Update to ${update.latest}` : "Updating…"}
    </button>
  );
}
