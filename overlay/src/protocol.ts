// Protocole JSON v1 (spec § 7.2) — miroir de psb-server/src/protocol.rs.

export type DetectorState = "warmup" | "normal" | "breakdown" | "cooldown" | "silence";

export type Layout = "circle" | "bottom";
export type IdleMode = "ambient" | "transparent";

export interface VisualSettings {
  primary_color: string;
  secondary_color: string;
  effect_intensity: number;
  layout: Layout;
  title_text: string;
  end_text: string;
  countdown_secs: number;
  idle_mode: IdleMode;
  /** Révision de l'image centrale (0 = pas d'image). */
  logo_rev: number;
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

export interface CountdownView {
  state: "idle" | "running" | "finished";
  remaining_ms: number;
  total_ms: number;
}

export type ServerMsg =
  /** `countdown` absent d'une app J3. */
  | { type: "hello"; v: number; settings: Settings; status: Status; countdown?: CountdownView }
  | { type: "frame"; t: number; b: number[]; bass: number; mid: number; high: number; energy: number; beat: number; state: DetectorState }
  | { type: "drop"; t: number; intensity: number }
  | { type: "settings"; settings: Settings }
  | ({ type: "status" } & Status)
  | ({ type: "countdown" } & CountdownView);

export const PROTOCOL_VERSION = 1;
