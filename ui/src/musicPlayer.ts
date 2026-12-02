// The music player's sound. The engine keeps the list of songs and says
// which plays and where; this window plays it through the speakers and
// says, four times a second, where the song really is. The engine reads
// the same file, so the lights can hear the song itself.
//
// Only the engine's own computer plays the sound: a phone used as a
// remote shows the player and drives it, but stays quiet.

import { useSyncExternalStore } from "react";
import { engine, Pref, Store, type CommandResult } from "./engine";

export const volumePref = new Pref<number>("darkrgb.volume", 0.8);
export const useVolume = () => useSyncExternalStore(volumePref.subscribe, volumePref.get);

/** True while this device would play but the browser wants a touch first. */
export const blocked = new Store(false);
export const useBlocked = () => useSyncExternalStore(blocked.subscribe, blocked.get);

/** Where the song is in this window, for a smooth progress bar here. */
export function localPosition(): number | null {
  return audio && loaded && !audio.paused ? audio.currentTime : null;
}

const audio = typeof Audio === "undefined" ? null : new Audio();
let loaded: string | null = null;
let ending = false;

/** How far the sound and the engine may differ before the sound is moved. */
const JUMP_S = 0.4;

function here(): boolean {
  const remote = engine.status.get()?.remote;
  return remote ? remote.local : true;
}

function follow(): void {
  if (!audio) return;
  const player = engine.live.get().player;
  const file = here() && player?.playing ? player.current : null;
  if (!file) {
    if (!audio.paused) audio.pause();
    return;
  }
  if (file !== loaded) {
    loaded = file;
    ending = false;
    audio.src = `/api/song/${encodeURIComponent(file)}`;
    audio.currentTime = engine.songPosition();
  }
  audio.volume = Math.max(0, Math.min(1, volumePref.get()));
  const at = engine.songPosition();
  if (audio.paused) {
    if (audio.readyState >= 1) audio.currentTime = at;
    audio.play().then(
      () => blocked.set(false),
      () => blocked.set(true),
    );
    return;
  }
  if (Math.abs(audio.currentTime - at) > JUMP_S) {
    // The engine moved: someone sought, or pressed play elsewhere.
    audio.currentTime = at;
  } else {
    engine.quiet({ type: "player_sync", position: audio.currentTime });
  }
}

/** Starts looking after the player's sound. Returns how to stop. */
export function startMusicPlayer(): () => void {
  if (audio) {
    audio.preload = "auto";
    audio.addEventListener("ended", () => {
      if (ending) return;
      ending = true;
      loaded = null;
      engine.send({ type: "player_ended" });
    });
  }
  const unsubscribe = [engine.live.subscribe(follow), volumePref.subscribe(() => audio && (audio.volume = volumePref.get()))];
  const timer = window.setInterval(follow, 250);
  return () => {
    unsubscribe.forEach((stop) => stop());
    window.clearInterval(timer);
    audio?.pause();
  };
}

/** Hands the engine songs for the player, one after another. */
export async function addSongs(files: File[]): Promise<CommandResult[]> {
  const results: CommandResult[] = [];
  for (const file of files) {
    try {
      const response = await fetch(`/api/music?name=${encodeURIComponent(file.name)}`, { method: "POST", body: file });
      const body = (await response.json()) as { ok: boolean; error?: string; file?: string };
      results.push(body.ok ? { ok: true, note: body.file ?? null } : { ok: false, error: body.error ?? "The song could not be kept." });
    } catch {
      results.push({ ok: false, error: `${file.name} could not be sent to darkRGB.` });
    }
  }
  return results;
}

/** Lets the browser play after a touch, when it refused to play by itself. */
export function unblock(): void {
  audio?.play().then(
    () => blocked.set(false),
    () => undefined,
  );
}
