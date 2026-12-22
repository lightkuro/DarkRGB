// The music player: a button in the top bar that shows what is playing,
// and a panel with the songs, the controls and where to add more.

import {
  ArrowDown,
  ArrowUp,
  ListMusic,
  Pause,
  Play,
  Plus,
  Repeat,
  Repeat1,
  Search,
  Shuffle,
  SkipBack,
  SkipForward,
  Timer,
  Trash2,
  Volume2,
  X,
} from "lucide-react";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  engine,
  knownTempo,
  Store,
  useLibrary,
  useLive,
  useStatus,
  type Repeat as RepeatMode,
  type SongMap,
  type Track,
  useExtension,
} from "../engine";
import { usePhone } from "./Phone";
import { addSongs, localPosition, unblock, useBlocked, useVolume, volumePref } from "../musicPlayer";
import { openMenu, SEPARATOR } from "./ContextMenu";
import { Switch } from "./ui";

export const musicOpen = new Store(false);
const useMusicOpen = () => useSyncExternalStore(musicOpen.subscribe, musicOpen.get);

const clock = (s: number) => {
  if (!Number.isFinite(s) || s <= 0) return "0:00";
  const m = Math.floor(s / 60);
  return `${m}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
};

const REPEAT_NEXT: Record<RepeatMode, RepeatMode> = { all: "one", one: "off", off: "all" };
const REPEAT_SAYS: Record<RepeatMode, string> = {
  all: "Repeat: the whole list. Click for one song.",
  one: "Repeat: this song. Click to stop at the end of the list.",
  off: "Stops after the last song. Click to repeat the list.",
};

/** Redraws a few times a second while something plays. */
function useTicking(on: boolean): void {
  const [, set] = useState(0);
  useEffect(() => {
    if (!on) return;
    const t = window.setInterval(() => set((n) => n + 1), 250);
    return () => window.clearInterval(t);
  }, [on]);
}

/** The top bar's part: a button, and the song playing with its controls. */
export function MusicButton() {
  const player = useLive().player;
  const tracks = useLibrary().music ?? [];
  const open = useMusicOpen();
  const current = tracks.find((t) => t.file === player?.current);
  return (
    <div className={`music-mini${current ? " has-song" : ""}`}>
      <button
        type="button"
        className={`music-open${open ? " active" : ""}`}
        aria-label="Music player"
        aria-expanded={open}
        title="Music player: play songs here, and the lights hear them directly"
        onClick={() => musicOpen.set(!open)}
      >
        <ListMusic size={16} aria-hidden /> <span className="music-label">Music</span>
      </button>
      {current && player && (
        <>
          <button
            type="button"
            className="icon-button"
            aria-label={player.playing ? "Pause" : "Play"}
            onClick={() => engine.send({ type: player.playing ? "player_pause" : "player_resume" })}
          >
            {player.playing ? <Pause size={15} /> : <Play size={15} />}
          </button>
          <button type="button" className="music-title" title={current.name} onClick={() => musicOpen.set(!open)}>
            {current.name}
          </button>
          <button type="button" className="icon-button" aria-label="Next song" onClick={() => engine.send({ type: "player_next" })}>
            <SkipForward size={15} />
          </button>
        </>
      )}
    </div>
  );
}

/** Where the song is, drawn as a bar that can be clicked or dragged. */
const PHASE_SAYS: Record<string, string> = {
  intro: "Intro",
  verse: "Verse",
  build: "Build",
  drop: "Drop",
  breakdown: "Breakdown",
  outro: "Outro",
  unknown: "Part",
};

/** The song's parts as they will play, drawn behind the progress bar. */
function SongParts({ map, length }: { map: SongMap; length: number }) {
  if (!length || map.parts.length === 0) return null;
  return (
    <div className="music-parts" aria-hidden>
      {map.parts.map((p, i) => (
        <span
          key={i}
          className={`music-part phase-${p.phase}`}
          style={{ left: `${(100 * p.start) / length}%`, width: `${(100 * (p.end - p.start)) / length}%`, opacity: 0.35 + 0.65 * p.energy }}
          title={`${PHASE_SAYS[p.phase] ?? "Part"} ${String.fromCharCode(65 + p.group)}, ${clock(p.start)} to ${clock(p.end)}`}
        />
      ))}
    </div>
  );
}

/** Which part is playing now, said in words. */
function PartNow({ map, playing, track }: { map: SongMap; playing: boolean; track?: Track }) {
  useTicking(playing);
  const at = localPosition() ?? engine.songPosition();
  const i = map.parts.findIndex((p) => at >= p.start && at < p.end);
  const part = map.parts[i];
  if (!part) return null;
  const next = map.parts[i + 1];
  return (
    <p className="music-part-now">
      <span className={`music-phase phase-${part.phase}`}>{PHASE_SAYS[part.phase]}</span>
      {next ? ` · ${PHASE_SAYS[next.phase]?.toLowerCase()} in ${Math.max(0, Math.ceil(next.start - at))} s` : ""}
      <span className="hint">
        {" "}
        · {Math.round(map.bpm)} BPM, read by {map.method === "beat_this" ? "Beat This!" : "darkRGB"}
        {track && knownTempo(track)?.from === "lookup" && (
          <>
            {" · "}
            <FromGetSongBpm track={track} />
          </>
        )}
      </span>
    </p>
  );
}

/** Which beat finder reads songs, and fetching Beat This!. */
const TEMPO_FROM = { you: "set by you", lookup: "from GetSongBPM", tag: "from the file's tag" } as const;

/** A link back to GetSongBPM, as it asks wherever its tempos are shown. */
function FromGetSongBpm({ track }: { track: Track }) {
  return (
    <a className="tempo-credit" href={track.found_at ?? "https://getsongbpm.com"} target="_blank" rel="noreferrer">
      Tempo from GetSongBPM
    </a>
  );
}

/**
 * A song's tempo: what it was read at, what is known and from where, set by
 * hand, or looked up online with the user's own GetSongBPM key.
 */
function TempoEditor({ track, here, onClose }: { track: Track; here: boolean; onClose: () => void }) {
  const player = useLive().player;
  const lookupOn = useExtension("tempo_lookup");
  const tempoLookup = useStatus()?.tempo_lookup;
  const lookup = lookupOn ? tempoLookup : undefined;
  const known = knownTempo(track);
  const [draft, setDraft] = useState(known ? String(known.bpm) : track.bpm ? String(Math.round(track.bpm)) : "");
  const [key, setKey] = useState("");
  const looking = player?.looking_up === track.file;
  const note = player?.lookup_note?.file === track.file ? player.lookup_note : null;
  const value = Number(draft);
  const valid = draft.trim() !== "" && Number.isFinite(value) && value >= 40 && value <= 250;
  const set = (bpm: number | null) => engine.send({ type: "set_track_tempo", file: track.file, bpm });
  return (
    <div className="tempo-editor" role="group" aria-label={`Tempo of ${track.name}`}>
      <p className="hint">
        {track.bpm ? `Read at ${Math.round(track.bpm * 10) / 10} beats a minute. ` : "Not read yet. "}
        {known
          ? `Known tempo ${known.bpm}, ${TEMPO_FROM[known.from]}: the beats are found in the sound at that tempo.`
          : "No tempo is known for it, so darkRGB judges the tempo from the sound alone."}{" "}
        {known?.from === "lookup" && <FromGetSongBpm track={track} />}
      </p>
      <div className="tempo-row">
        <label className="tempo-field">
          <span>Tempo</span>
          <input
            type="number"
            min={40}
            max={250}
            step={0.1}
            value={draft}
            aria-label="Tempo in beats a minute"
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && valid) set(value);
              if (e.key === "Escape") onClose();
            }}
          />
        </label>
        <button type="button" className="button small" disabled={!valid} onClick={() => set(value)}>
          Set
        </button>
        {!!track.your_bpm && (
          <button type="button" className="button small subtle" onClick={() => set(null)}>
            Forget mine
          </button>
        )}
        {here && lookup?.has_key && (
          <button
            type="button"
            className="button small"
            disabled={looking}
            title="Sends the song's title and artist to GetSongBPM, with your key."
            onClick={() => engine.send({ type: "look_up_tempo", file: track.file })}
          >
            <Search size={13} /> {looking ? "Looking up…" : "Look up online"}
          </button>
        )}
        <button type="button" className="icon-button" aria-label="Close" onClick={onClose}>
          <X size={14} />
        </button>
      </div>
      {note && <p className={`callout ${note.ok ? "note" : "error"}`}>{note.ok ? `Found: ${note.message}.` : note.message}</p>}
      {here && lookup && !lookup.has_key && (
        <div className="tempo-key">
          <p className="hint">
            To look tempos up online, get a free key from{" "}
            <a href="https://getsongbpm.com/api" target="_blank" rel="noreferrer">
              GetSongBPM
            </a>{" "}
            and paste it here. It stays on this computer. A lookup sends only the key and the song's title and
            artist, and only when you press the button.
          </p>
          <div className="tempo-row">
            <input
              type="password"
              autoComplete="off"
              placeholder="GetSongBPM key"
              aria-label="GetSongBPM key"
              value={key}
              onChange={(e) => setKey(e.target.value)}
            />
            <button
              type="button"
              className="button small"
              disabled={!key.trim()}
              onClick={() => {
                engine.send({ type: "set_tempo_key", key: key.trim() });
                setKey("");
              }}
            >
              Keep key
            </button>
          </div>
        </div>
      )}
      {here && lookup?.has_key && (
        <button type="button" className="link-button hint" onClick={() => engine.send({ type: "set_tempo_key", key: "" })}>
          Forget the GetSongBPM key
        </button>
      )}
    </div>
  );
}

function FinderChoice() {
  const finder = useStatus()?.beat_finder;
  // With Beat This! switched off there is only one finder to choose.
  const beatThisOn = useExtension("beat_this");
  if (!finder || !beatThisOn) return null;
  const choose = (which: string) => engine.send({ type: "set_beat_finder", finder: which });
  return (
    <div className="music-finder">
      <span>Find the beat with</span>
      <div className="segmented" role="radiogroup" aria-label="Beat finder">
        <button type="button" role="radio" aria-checked={finder.chosen === "darkrgb"} className={finder.chosen === "darkrgb" ? "selected" : ""} onClick={() => choose("darkrgb")}>
          darkRGB
        </button>
        <button
          type="button"
          role="radio"
          aria-checked={finder.chosen === "beat_this"}
          className={finder.chosen === "beat_this" ? "selected" : ""}
          disabled={finder.downloading}
          title="A neural network that also finds where bars start. Fetched once (11 MB) when first chosen."
          onClick={() => (finder.installed ? choose("beat_this") : engine.send({ type: "install_beat_finder" }))}
        >
          Beat This!{finder.installed ? "" : " (11 MB)"}
        </button>
      </div>
      {finder.downloading && (
        <span className="hint">Fetching… {finder.total ? Math.round((100 * finder.got) / finder.total) : 0}%</span>
      )}
      {finder.error && <p className="callout error">{finder.error}</p>}
    </div>
  );
}

function Progress({ track, playing, map }: { track: Track | undefined; playing: boolean; map?: SongMap | null }) {
  useTicking(playing);
  const ref = useRef<HTMLDivElement>(null);
  const length = track?.seconds ?? 0;
  const at = Math.min(length || Infinity, localPosition() ?? engine.songPosition());
  const seek = (clientX: number) => {
    const box = ref.current?.getBoundingClientRect();
    if (!box || !length) return;
    const position = Math.max(0, Math.min(1, (clientX - box.left) / box.width)) * length;
    engine.send({ type: "player_seek", position });
  };
  return (
    <div className="music-progress">
      <span>{clock(at)}</span>
      <div
        ref={ref}
        className="music-bar"
        role="slider"
        aria-label="Place in the song"
        aria-valuemin={0}
        aria-valuemax={Math.round(length)}
        aria-valuenow={Math.round(at)}
        tabIndex={0}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          seek(e.clientX);
        }}
        onPointerMove={(e) => e.buttons === 1 && seek(e.clientX)}
        onKeyDown={(e) => {
          if (e.key === "ArrowRight") engine.send({ type: "player_seek", position: at + 5 });
          if (e.key === "ArrowLeft") engine.send({ type: "player_seek", position: Math.max(0, at - 5) });
          e.stopPropagation();
        }}
      >
        {map && map.file === track?.file && <SongParts map={map} length={length} />}
        <div className="music-bar-fill" style={{ width: length ? `${(100 * at) / length}%` : "0%" }} />
      </div>
      <span>{clock(length)}</span>
    </div>
  );
}

/** The player itself: what plays, its controls, and the songs. */
export function PlayerBody({ inLive = false }: { inLive?: boolean }) {
  const live = useLive();
  const player = live.player;
  const tracks = useLibrary().music ?? [];
  const status = useStatus();
  const volume = useVolume();
  const blocked = useBlocked();
  const [busy, setBusy] = useState(0);
  const [dragging, setDragging] = useState(false);
  const [tempoFor, setTempoFor] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);

  const here = status?.remote ? status.remote.local : true;
  const lookupOn = useExtension("tempo_lookup");
  const phone = usePhone();
  const current = tracks.find((t) => t.file === player?.current);
  const add = async (files: File[]) => {
    const songs = files.filter((f) => f.type.startsWith("audio/") || /\.(mp3|wav|ogg|oga|flac|m4a|aac|opus|webm)$/i.test(f.name));
    if (songs.length === 0) {
      engine.toast("error", "Those do not look like songs. MP3, WAV, OGG, FLAC and M4A work.");
      return;
    }
    setBusy((n) => n + songs.length);
    const results = await addSongs(songs);
    setBusy((n) => n - songs.length);
    const failed = results.filter((r) => !r.ok);
    if (failed.length) engine.toast("error", failed[0]?.error ?? "A song could not be added.");
  };
  const listening = !player?.listen
    ? "The lights hear the computer's sound, as for any other music."
    : player.reading === player.current && player.current
      ? "Reading the song… the lights hear the computer's sound until it is read."
      : player.direct
        ? `The lights hear the song itself${current?.bpm ? `, with its beat found over the whole song (${Math.round(current.bpm)} a minute)` : ""}.`
        : "The lights will hear the song itself while it plays.";

  return (
    <div
      className={`music-body${dragging ? " dragging" : ""}${inLive ? " in-live" : ""}`}
      onDragOver={(e) => {
        if (Array.from(e.dataTransfer.types).includes("Files")) {
          e.preventDefault();
          setDragging(true);
        }
      }}
      onDragLeave={() => setDragging(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDragging(false);
        void add(Array.from(e.dataTransfer.files));
      }}
    >
      <div className="music-now">
        <strong className="music-now-title">{current?.name ?? (tracks.length ? "Nothing playing" : "No songs yet")}</strong>
        <Progress track={current} playing={!!player?.playing} map={player?.map} />
        {player?.map && player.map.file === current?.file && <PartNow map={player.map} playing={!!player.playing} track={current} />}
        <div className="music-controls">
          <button
            type="button"
            className={`icon-button${player?.shuffle ? " active" : ""}`}
            aria-label="Shuffle"
            aria-pressed={!!player?.shuffle}
            title={player?.shuffle ? "Shuffle is on" : "Play the list in order. Click to shuffle."}
            onClick={() => engine.send({ type: "set_player", shuffle: !player?.shuffle })}
          >
            <Shuffle size={16} />
          </button>
          <button type="button" className="icon-button" aria-label="Previous song" onClick={() => engine.send({ type: "player_previous" })}>
            <SkipBack size={18} />
          </button>
          <button
            type="button"
            className="music-play"
            aria-label={player?.playing ? "Pause" : "Play"}
            disabled={tracks.length === 0}
            onClick={() => engine.send({ type: player?.playing ? "player_pause" : "player_resume" })}
          >
            {player?.playing ? <Pause size={20} /> : <Play size={20} />}
          </button>
          <button type="button" className="icon-button" aria-label="Next song" onClick={() => engine.send({ type: "player_next" })}>
            <SkipForward size={18} />
          </button>
          <button
            type="button"
            className={`icon-button${player?.repeat !== "off" ? " active" : ""}`}
            aria-label="Repeat"
            title={REPEAT_SAYS[player?.repeat ?? "all"]}
            onClick={() => engine.send({ type: "set_player", repeat: REPEAT_NEXT[player?.repeat ?? "all"] })}
          >
            {player?.repeat === "one" ? <Repeat1 size={16} /> : <Repeat size={16} />}
          </button>
        </div>
        {here ? (
          <label className="music-volume">
            <Volume2 size={14} aria-hidden />
            <input
              type="range"
              className="slider"
              min={0}
              max={1}
              step={0.01}
              aria-label="Volume"
              value={volume}
              style={{ "--fill": `${volume * 100}%` } as React.CSSProperties}
              onChange={(e) => volumePref.set(Number(e.target.value))}
            />
          </label>
        ) : (
          <p className="hint">The song plays on the computer running darkRGB; this device drives it.</p>
        )}
        {blocked && here && (
          <button type="button" className="button small" onClick={unblock}>
            Let this window play sound
          </button>
        )}
      </div>

      <div className="music-listen">
        <span>
          Lights hear the song itself
          <span className="hint"> {listening}</span>
        </span>
        <Switch
          checked={player?.listen ?? true}
          label="Lights hear the song itself"
          onChange={(listen) => engine.send({ type: "set_player", listen })}
        />
      </div>

      <FinderChoice />

      <div className="music-add">
        <button type="button" className="button small" onClick={() => input.current?.click()}>
          <Plus size={13} /> Add songs
        </button>
        <span className="hint">
          {busy > 0 ? `Adding ${busy}…` : phone ? "MP3, WAV, OGG, FLAC, M4A." : "or drop them here. MP3, WAV, OGG, FLAC, M4A."}
        </span>
        <input
          ref={input}
          type="file"
          accept="audio/*,.mp3,.wav,.ogg,.flac,.m4a,.aac,.opus"
          multiple
          hidden
          onChange={(e) => {
            void add(Array.from(e.target.files ?? []));
            e.target.value = "";
          }}
        />
      </div>

      {tracks.length > 0 && (
        <ol className="music-list">
          {tracks.map((track, i) => {
            const playing = track.file === player?.current;
            const known = knownTempo(track);
            const menu = (e: React.MouseEvent) =>
              openMenu(
                e,
                [
                  { label: "Play", icon: <Play size={14} />, action: () => engine.send({ type: "play_track", file: track.file }) },
                  { label: "Tempo…", icon: <Timer size={14} />, action: () => setTempoFor(track.file) },
                  ...(here && lookupOn && status?.tempo_lookup?.has_key
                    ? [
                        {
                          label: "Look up tempo online",
                          icon: <Search size={14} />,
                          disabled: !!player?.looking_up,
                          action: () => {
                            setTempoFor(track.file);
                            engine.send({ type: "look_up_tempo", file: track.file });
                          },
                        },
                      ]
                    : []),
                  SEPARATOR,
                  {
                    label: "Move up",
                    icon: <ArrowUp size={14} />,
                    disabled: i === 0,
                    action: () => engine.send({ type: "move_track", file: track.file, to: i - 1 }),
                  },
                  {
                    label: "Move down",
                    icon: <ArrowDown size={14} />,
                    disabled: i === tracks.length - 1,
                    action: () => engine.send({ type: "move_track", file: track.file, to: i + 1 }),
                  },
                  SEPARATOR,
                  {
                    label: "Take out of the list",
                    icon: <Trash2 size={14} />,
                    danger: true,
                    action: () => engine.send({ type: "remove_track", file: track.file }),
                  },
                ],
                track.name,
              );
            return (
              <li key={track.file} className={playing ? "playing" : ""} onContextMenu={menu}>
                <button type="button" className="music-track" onClick={() => engine.send({ type: "play_track", file: track.file })}>
                  <span className="music-track-mark">{playing && player?.playing ? <Volume2 size={13} /> : i + 1}</span>
                  <span className="music-track-name">{track.name}</span>
                  <span className="music-track-info" title={known ? `Known tempo ${known.bpm}, ${TEMPO_FROM[known.from]}` : undefined}>
                    {player?.looking_up === track.file
                      ? "looking up… · "
                      : track.bpm
                        ? `${Math.round(track.bpm)} bpm${known ? " ✓" : ""} · `
                        : player?.reading === track.file
                          ? "reading… · "
                          : ""}
                    {track.seconds ? clock(track.seconds) : ""}
                  </span>
                </button>
                <button type="button" className="icon-button" aria-label={`Options for ${track.name}`} onClick={menu}>
                  ⋯
                </button>
                {tempoFor === track.file && <TempoEditor track={track} here={here} onClose={() => setTempoFor(null)} />}
              </li>
            );
          })}
        </ol>
      )}
      {tracks.length === 0 && (
        <p className="hint music-empty">
          {here
            ? "Add songs from this computer. darkRGB keeps a copy, plays them here, and reads each one whole, so the lights get its exact beat instead of guessing it from the speakers."
            : "Add songs from this device. darkRGB keeps a copy on the computer, plays them there, and reads each one whole, so the lights get its exact beat instead of guessing it from the speakers."}
        </p>
      )}
    </div>
  );
}

/** The player as a panel that opens from the top bar, over any view. */
export function MusicPanel() {
  const open = useMusicOpen();
  useEffect(() => {
    if (!open) return;
    const close = (e: KeyboardEvent) => e.key === "Escape" && musicOpen.set(false);
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, [open]);
  if (!open) return null;
  return (
    <div className="music-panel" role="dialog" aria-label="Music player">
      <div className="music-head">
        <h2>
          <ListMusic size={16} aria-hidden /> Music
        </h2>
        <button type="button" className="icon-button" aria-label="Close" onClick={() => musicOpen.set(false)}>
          <X size={16} />
        </button>
      </div>
      <PlayerBody />
    </div>
  );
}
