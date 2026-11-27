// État en direct de l'UI (vumètre, voyants, statut), alimenté par le WebSocket.

import type { CountdownView, DetectorState, ServerMsg, Status } from "../../../overlay/src/protocol.ts";
import type { CountdownLocal } from "./labels.ts";

const RELEASE_TAU_MS = 100;
const BEAT_TAU_MS = 50;
const DROP_TAU_MS = 250;

export interface Live {
  level: number;
  bass: number;
  beat: number;
  drop: number;
  state: DetectorState | null;
  status: Status | null;
  connected: boolean;
  /** Cibles des barres (dernière trame) ; attaque immédiate, relâche progressive. */
  targetLevel: number;
  targetBass: number;
  countdown: CountdownLocal;
}

const IDLE_COUNTDOWN: CountdownView = { state: "idle", remaining_ms: 0, total_ms: 0 };

function setCountdown(l: Live, c: CountdownView, nowMs: number): void {
  l.countdown = { state: c.state, endsAt: nowMs + c.remaining_ms, totalMs: c.total_ms };
}

export function initialLive(): Live {
  return { level: 0, bass: 0, beat: 0, drop: 0, state: null, status: null, connected: false, targetLevel: 0, targetBass: 0, countdown: { state: "idle", endsAt: 0, totalMs: 0 } };
}

export function applyMessage(l: Live, msg: ServerMsg, nowMs = 0): void {
  switch (msg.type) {
    case "frame":
      l.targetLevel = msg.energy;
      l.targetBass = msg.bass;
      l.level = Math.max(l.level, msg.energy);
      l.bass = Math.max(l.bass, msg.bass);
      l.beat = Math.max(l.beat, msg.beat);
      l.state = msg.state;
      break;
    case "drop":
      l.drop = 1;
      break;
    case "hello":
      l.status = msg.status;
      setCountdown(l, msg.countdown ?? IDLE_COUNTDOWN, nowMs);
      break;
    case "status": {
      const { type: _type, ...status } = msg;
      l.status = status;
      break;
    }
    case "settings":
      break;
    case "countdown":
      setCountdown(l, msg, nowMs);
      break;
  }
}

export function tick(l: Live, dtMs: number): void {
  const release = 1 - Math.exp(-dtMs / RELEASE_TAU_MS);
  const level = l.connected ? l.targetLevel : 0;
  const bass = l.connected ? l.targetBass : 0;
  l.level = level > l.level ? level : l.level + (level - l.level) * release;
  l.bass = bass > l.bass ? bass : l.bass + (bass - l.bass) * release;
  l.beat *= Math.exp(-dtMs / BEAT_TAU_MS);
  l.drop *= Math.exp(-dtMs / DROP_TAU_MS);
}
