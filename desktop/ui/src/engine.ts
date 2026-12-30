// The Rust side of the app. Types mirror desktop/engine/src/lib.rs.
import { Channel, invoke } from "@tauri-apps/api/core";

export type Settings = {
  microphone: string | null;
  output: string | null;
  key: number;
  scale: "all" | "major" | "minor";
  response: number;
};

export type Status = {
  microphone: string | null;
  microphoneProblem: string | null;
  microphoneDelayMs: number | null;
  output: string | null;
  outputProblem: string | null;
};

export type VoiceFrame = { time: number; pitch: number | null; level: number };

export type EngineEvent =
  | ({ type: "status" } & Status)
  | { type: "voice"; frames: VoiceFrame[] }
  | { type: "noteOn"; time: number; note: number; velocity: number }
  | { type: "noteOff"; time: number; note: number };

export type Devices = {
  microphones: { id: string; name: string }[];
  outputs: string[];
  ownPort: "yes" | "preview" | "no";
};

export function start(settings: Settings, onEvent: (event: EngineEvent) => void) {
  return invoke<void>("start", { settings, onEvent: new Channel(onEvent) });
}

export const apply = (settings: Settings) => invoke<void>("apply", { settings });
export const devices = () => invoke<Devices>("devices");
