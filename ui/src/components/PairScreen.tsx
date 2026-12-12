// Shown on a phone or another computer before it is let in: the engine
// asks for the six digits displayed on the computer it runs on. Opened
// from the QR code, the digits come in the link and are sent at once.

import { useEffect, useRef, useState } from "react";
import { engine } from "../engine";

export function PairScreen() {
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const digits = code.replace(/\D/g, "");
  const send = async (typed: string) => {
    if (typed.length !== 6) return;
    setBusy(true);
    const result = await engine.pair(typed);
    setBusy(false);
    if (!result.ok) {
      setError(result.error ?? "That did not work.");
      setCode("");
    }
  };
  const submit = async () => {
    if (!busy) await send(digits);
  };
  const tried = useRef(false);
  useEffect(() => {
    if (tried.current) return;
    tried.current = true;
    const fromLink = engine.takeLinkCode();
    if (fromLink) {
      setCode(fromLink);
      void send(fromLink);
    }
  }, []);
  return (
    <div className="offline pair" role="dialog" aria-modal="true" aria-label="Pair this device">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <h1>Enter the code</h1>
        <p>
          This is darkRGB running on another computer. To use it from this device, type the six digits it shows
          in Settings, under "Other devices". This device is then remembered.
        </p>
        <input
          className="pair-code"
          type="text"
          inputMode="numeric"
          autoComplete="one-time-code"
          aria-label="Pairing code"
          placeholder="000 000"
          maxLength={9}
          autoFocus
          value={code}
          onChange={(e) => {
            setCode(e.target.value);
            setError(null);
          }}
        />
        {error && <p className="callout error">{error}</p>}
        <button type="submit" className="button" disabled={digits.length !== 6 || busy}>
          Connect
        </button>
      </form>
    </div>
  );
}
