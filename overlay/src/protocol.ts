// Protocole JSON v1 (spec § 7.2) — miroir de psb-server/src/protocol.rs.

export type DetectorState = "warmup" | "normal" | "breakdown" | "cooldown" | "silence";

export interface VisualSettings {
  primary_color: string;
  secondary_color: string;
  effect_intensity: number;
}

export interface Settings {
  analysis: { sensitivity: number; drop_threshold: number; smoothing: number };
  visual: VisualSettings;
}

export type CaptureState = "stopped" | "starting" | "running" | "lost";

export interface Status {
  /** `capture === "running"` (champ historique). */
  capturing: boolean;
  capture: CaptureState;
  source: string | null;
  clients: number;
}

export type ServerMsg =
  | { type: "hello"; v: number; settings: Settings; status: Status }
  | { type: "frame"; t: number; b: number[]; bass: number; mid: number; high: number; energy: number; beat: number; state: DetectorState }
  | { type: "drop"; t: number; intensity: number }
  | { type: "settings"; settings: Settings }
  | ({ type: "status" } & Status);

export const PROTOCOL_VERSION = 1;
