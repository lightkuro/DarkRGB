// Test patterns, in the Lights panel: what to send the lights while finding
// and wiring them. One LED by its number, stripes, blocks of colour, the
// middle, the quarters, the ends, marks to count by, one colour, a running
// dot. The engine shows them in place of the show, even while stopped,
// until the test is ended. Nothing here is saved in the show.

import { ChevronRight, Footprints, Minus, Plus, ScanLine, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { engine, perFrame, useLive, useSelection, useShow, type Show, type TestPattern, type TestSetup } from "../engine";
import { Slider, Switch } from "./ui";

type Kind = TestPattern["type"];

/** The patterns, in the order they are offered, each with what it is for. */
const PATTERNS: { kind: Kind; name: string; hint: string }[] = [
  { kind: "one", name: "One LED", hint: "Light one LED by its number, to find where it is" },
  { kind: "zebra", name: "Zebra", hint: "On and off in turn, to count LEDs and see gaps" },
  { kind: "blocks", name: "Colour blocks", hint: "Blocks of red, green and blue (or yellow): the first block red means the colour order is right" },
  { kind: "middle", name: "Middle", hint: "The middle LED of a strip; a cross through a matrix" },
  { kind: "quarters", name: "Quarters", hint: "Red, green, blue and white quarters, from the start (a matrix: its four corners)" },
  { kind: "ends", name: "Ends", hint: "The first LED green and the last red, to see which way it runs" },
  { kind: "marks", name: "Count marks", hint: "The first LED green, every tenth white and every fiftieth yellow" },
  { kind: "solid", name: "One colour", hint: "Every LED red, green, blue or white: the colour order, and the power at full" },
  { kind: "chase", name: "Chase", hint: "One LED running from the first to the last, to see the direction" },
];

/** A pattern of a kind, with the settings it had last, or sensible ones. */
function patternOf(kind: Kind, last: Partial<Record<Kind, TestPattern>>): TestPattern {
  const kept = last[kind];
  if (kept) return kept;
  switch (kind) {
    case "one":
      return { type: "one", at: 0 };
    case "zebra":
      return { type: "zebra", every: 1 };
    case "blocks":
      return { type: "blocks", every: 5, colours: "rgb" };
    case "marks":
      return { type: "marks", every: 10 };
    case "solid":
      return { type: "solid", colour: "red" };
    case "chase":
      return { type: "chase", speed: 20 };
    default:
      return { type: kind } as TestPattern;
  }
}

/** Ten cells of the pattern, for its button. */
function preview(kind: Kind): string[] {
  const [r, g, b, y, w, o] = ["#ff3b30", "#30d158", "#2f6bff", "#ffd60a", "#f2f2f2", "transparent"];
  switch (kind) {
    case "one":
      return [o, o, o, w, o, o, o, o, o, o];
    case "zebra":
      return [w, o, w, o, w, o, w, o, w, o];
    case "blocks":
      return [r, r, g, g, b, b, r, r, g, g];
    case "middle":
      return [o, o, o, o, w, w, o, o, o, o];
    case "quarters":
      return [r, r, r, g, g, b, b, b, w, w];
    case "ends":
      return [g, o, o, o, o, o, o, o, o, r];
    case "marks":
      return [g, o, o, o, w, o, o, o, o, y];
    case "solid":
      return [r, r, r, r, r, r, r, r, r, r];
    case "chase":
      return [o, o, o, o, "#555", "#888", w, o, o, o];
  }
}

/** A short description of what is showing, for the stage and the panel. */
export function describeTest(test: TestSetup, show: Show): string {
  const p = test.pattern;
  const name = PATTERNS.find((x) => x.kind === p.type)?.name ?? "Test pattern";
  const what =
    p.type === "one"
      ? `LED ${p.at + 1}`
      : p.type === "zebra"
        ? `Zebra, ${p.every} at a time,`
        : p.type === "blocks"
          ? `Colour blocks of ${p.every}`
          : p.type === "marks"
            ? `A mark every ${p.every}`
            : p.type === "solid"
              ? `All ${p.colour}`
              : name;
  const light = test.light === null ? "every light" : (show.fixtures.find((f) => f.id === test.light)?.name ?? "a light");
  return `${what} on ${light}`;
}

/** The LEDs a test marks that are worth a number on the stage: the one LED,
 * the ends, the count marks. Each as its place in the whole frame (to find
 * it among the stage's positions) and its number as shown (from 1). */
export function testLabels(test: TestSetup, show: Show): { at: number; number: number }[] {
  const p = test.pattern;
  const out: { at: number; number: number }[] = [];
  let offset = 0;
  for (const f of show.fixtures) {
    const n = f.shape.type === "strip" ? f.shape.count : f.shape.cols * f.shape.rows;
    if (test.light === null || test.light === f.id) {
      let marked: number[] = [];
      if (p.type === "one" && p.at < n) marked = [p.at];
      else if (p.type === "ends") marked = n > 1 ? [0, n - 1] : [0];
      else if (p.type === "marks") {
        // Too many numbers would hide the lights: then only the yellow ones.
        const step = n / p.every > 40 ? p.every * 5 : p.every;
        marked = [0];
        for (let i = step - 1; i < n; i += step) if (i > 0) marked.push(i);
      }
      for (const i of marked) out.push({ at: offset + i, number: i + 1 });
    }
    offset += n;
  }
  return out;
}

const sendTest = perFrame((test: TestSetup | null) => engine.send({ type: "set_test", test }));

/** A whole number with a minus and a plus beside it. */
function Stepper({
  label,
  value,
  min,
  max,
  onChange,
  onStep,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
  /** One more or one less than the latest value, which quick presses may
   * have moved past the one shown. */
  onStep: (by: number) => void;
}) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  const commit = (raw: string) => {
    const n = Math.round(Number(raw));
    if (Number.isFinite(n)) onChange(Math.min(Math.max(n, min), max));
    else setText(String(value));
  };
  return (
    <div className="stepper" role="group" aria-label={label}>
      <button type="button" className="icon-button" aria-label={`${label}: one less`} disabled={value <= min} onClick={() => onStep(-1)}>
        <Minus size={14} />
      </button>
      <input
        type="text"
        inputMode="numeric"
        aria-label={label}
        value={text}
        onChange={(e) => setText(e.target.value.replace(/[^0-9]/g, ""))}
        onBlur={(e) => commit(e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter") commit(e.currentTarget.value);
          if (e.key === "ArrowUp") onStep(1);
          if (e.key === "ArrowDown") onStep(-1);
        }}
      />
      <button type="button" className="icon-button" aria-label={`${label}: one more`} disabled={value >= max} onClick={() => onStep(1)}>
        <Plus size={14} />
      </button>
    </div>
  );
}

export function TestPatterns({ startOpen = false }: { startOpen?: boolean } = {}) {
  const show = useShow();
  const live = useLive();
  const picked = useSelection();
  const active = live.test ?? null;
  const [open, setOpen] = useState(startOpen);
  // What was last set for each kind, so going back to one keeps it.
  const [last, setLast] = useState<Partial<Record<Kind, TestPattern>>>({});
  const [walking, setWalking] = useState(false);
  // The settings used when a test starts; while one shows, it is the truth.
  const [draft, setDraft] = useState<Omit<TestSetup, "pattern">>({ light: null, level: 0.5, others: false });

  // The test as last sent, ahead of the engine's word on it.
  // The engine's echoes of earlier sends can arrive after a later one, so
  // for a moment after sending, what was sent is believed over them.
  const latest = useRef<TestSetup | null>(active);
  const sentAt = useRef(0);
  useEffect(() => {
    if (Date.now() - sentAt.current > 600) latest.current = active;
  }, [active]);
  const setup: Omit<TestSetup, "pattern"> = active ? { light: active.light, level: active.level, others: active.others } : draft;
  const lightCount = (id: number | null) =>
    show
      ? id === null
        ? Math.max(1, ...show.fixtures.map((f) => (f.shape.type === "strip" ? f.shape.count : f.shape.cols * f.shape.rows)))
        : (() => {
            const f = show.fixtures.find((x) => x.id === id);
            return f ? (f.shape.type === "strip" ? f.shape.count : f.shape.cols * f.shape.rows) : 1;
          })()
      : 1;
  const count = lightCount(setup.light);

  // Walking: one LED steps along by itself, two a second.
  useEffect(() => {
    if (!walking || active?.pattern.type !== "one") return;
    const timer = setInterval(() => {
      const now = engine.live.get().test;
      if (now?.pattern.type !== "one") return;
      sendTest({ ...now, pattern: { type: "one", at: (now.pattern.at + 1) % lightCount(now.light) } });
    }, 500);
    return () => clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [walking, active?.pattern.type]);
  useEffect(() => {
    if (!active) setWalking(false);
  }, [active]);

  if (!show || show.fixtures.length === 0) return null;

  const send = (test: TestSetup | null) => {
    latest.current = test;
    sentAt.current = Date.now();
    sendTest(test);
  };
  const start = (pattern: TestPattern, more: Partial<Omit<TestSetup, "pattern">> = {}) => {
    setLast((l) => ({ ...l, [pattern.type]: pattern }));
    send({ ...(latest.current ?? setup), ...more, pattern });
  };
  const change = (more: Partial<Omit<TestSetup, "pattern">>) => {
    if (latest.current) send({ ...latest.current, ...more });
    else setDraft((d) => ({ ...d, ...more }));
  };
  const end = () => send(null);
  // A step from the latest number, kept in range.
  const step = (by: number, max: number) => {
    const now = latest.current?.pattern;
    if (now?.type === "one") start({ type: "one", at: Math.min(Math.max(now.at + by, 0), max - 1) });
    else if (now && "every" in now) start({ ...now, every: Math.min(Math.max(now.every + by, 1), 1000) });
  };
  // A light picked on the stage is the one a new test goes to.
  const choose = () => {
    if (!open && !active && picked.length === 1) setDraft((d) => ({ ...d, light: picked[0]! }));
    setOpen(!open);
  };

  const p = active?.pattern;
  return (
    <section className={`test-patterns ${active ? "on" : ""}`} aria-label="Test patterns">
      <button type="button" className="test-head" aria-expanded={open} onClick={choose}>
        <ScanLine size={15} aria-hidden />
        <span className="test-title">Test patterns</span>
        {active && <span className="test-now">{describeTest(active, show)}</span>}
        <ChevronRight size={15} className={`chevron ${open ? "open" : ""}`} aria-hidden />
      </button>
      {active && !open && (
        <button type="button" className="button small subtle test-end" onClick={end}>
          <X size={13} /> End test
        </button>
      )}
      {open && (
        <div className="test-body">
          <label className="field">
            <span className="field-head">
              <span>Show it on</span>
            </span>
            <select
              value={setup.light ?? ""}
              onChange={(e) => change({ light: e.target.value === "" ? null : Number(e.target.value) })}
            >
              <option value="">Every light</option>
              {show.fixtures.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.name}
                </option>
              ))}
            </select>
          </label>

          <div className="test-grid" role="radiogroup" aria-label="Pattern">
            {PATTERNS.map((x) => (
              <button
                key={x.kind}
                type="button"
                role="radio"
                aria-checked={p?.type === x.kind}
                className={`test-choice ${p?.type === x.kind ? "selected" : ""}`}
                title={x.hint}
                onClick={() => start(patternOf(x.kind, last))}
              >
                <span className="test-cells" aria-hidden>
                  {preview(x.kind).map((c, i) => (
                    <i key={i} style={{ background: c }} />
                  ))}
                </span>
                {x.name}
              </button>
            ))}
          </div>

          {p?.type === "one" && (
            <div className="field">
              <span className="field-head">
                <span>LED number</span>
                <span className="hint">of {count}</span>
              </span>
              <div className="test-row">
                <Stepper
                  label="LED number"
                  value={p.at + 1}
                  min={1}
                  max={count}
                  onChange={(n) => start({ type: "one", at: n - 1 })}
                  onStep={(by) => step(by, count)}
                />
                <button
                  type="button"
                  className={`chip ${walking ? "selected" : ""}`}
                  aria-pressed={walking}
                  title="Step along by itself, two LEDs a second"
                  onClick={() => setWalking(!walking)}
                >
                  <Footprints size={13} /> Walk
                </button>
              </div>
              <p className="hint">Counted from 1 at the end the data wire goes in. WLED counts from 0: this is its LED {p.at}.</p>
            </div>
          )}
          {(p?.type === "zebra" || p?.type === "blocks" || p?.type === "marks") && (
            <div className="field">
              <span className="field-head">
                <span>{p.type === "marks" ? "A mark every" : "LEDs in each"}</span>
              </span>
              <div className="test-row">
                <Stepper label="Every" value={p.every} min={1} max={1000} onChange={(every) => start({ ...p, every })} onStep={(by) => step(by, 1000)} />
                {[1, 5, 10].map((n) => (
                  <button key={n} type="button" className={`chip ${p.every === n ? "selected" : ""}`} onClick={() => start({ ...p, every: n })}>
                    {n}
                  </button>
                ))}
              </div>
            </div>
          )}
          {p?.type === "blocks" && (
            <div className="segmented" role="radiogroup" aria-label="Colours">
              {(["rgb", "ryb"] as const).map((c) => (
                <button key={c} type="button" role="radio" aria-checked={p.colours === c} className={p.colours === c ? "selected" : ""} onClick={() => start({ ...p, colours: c })}>
                  {c === "rgb" ? "Red, green, blue" : "Red, yellow, blue"}
                </button>
              ))}
            </div>
          )}
          {p?.type === "solid" && (
            <div className="segmented" role="radiogroup" aria-label="Colour">
              {(["red", "green", "blue", "white"] as const).map((c) => (
                <button key={c} type="button" role="radio" aria-checked={p.colour === c} className={p.colour === c ? "selected" : ""} onClick={() => start({ ...p, colour: c })}>
                  {c[0]!.toUpperCase() + c.slice(1)}
                </button>
              ))}
            </div>
          )}
          {p?.type === "chase" && (
            <Slider
              label="LEDs a second"
              min={1}
              max={120}
              step={1}
              value={p.speed}
              format={(v) => `${Math.round(v)}`}
              onChange={(speed) => start({ ...p, speed })}
            />
          )}

          <Slider label="Brightness" min={0.05} max={1} step={0.05} value={setup.level} format={(v) => `${Math.round(v * 100)}%`} onChange={(level) => change({ level })} />
          {setup.light !== null && (
            <div className="field inline">
              <span>The show plays on the other lights</span>
              <Switch checked={setup.others} label="The show plays on the other lights" onChange={(others) => change({ others })} />
            </div>
          )}
          {live.disconnected && <p className="callout error">Disconnected: nothing is sent, so the lights cannot show it.</p>}
          {active ? (
            <button type="button" className="button wide" onClick={end}>
              <X size={14} /> End test
            </button>
          ) : (
            <p className="hint">Pick a pattern to show it, in place of the show, even while stopped. End it here or on the stage.</p>
          )}
        </div>
      )}
    </section>
  );
}
