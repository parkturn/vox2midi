// The Rust side of the app. Types mirror desktop/engine/src/lib.rs.
import { Channel, invoke } from "@tauri-apps/api/core";

export type Instrument = "keys" | "strings" | "lead" | "pad";

export type Settings = {
  microphone: string | null;
  output: string | null;
  key: number;
  scale: "all" | "major" | "minor";
  response: number;
  /** The built-in instrument to play on, too. */
  sound: Instrument | null;
};

export type Status = {
  microphone: string | null;
  microphoneProblem: string | null;
  microphoneDelayMs: number | null;
  output: string | null;
  outputProblem: string | null;
  sound: boolean;
};

export type VoiceFrame = { time: number; pitch: number | null; level: number };

export type EngineEvent =
  | ({ type: "status" } & Status)
  | { type: "voice"; frames: VoiceFrame[] }
  | { type: "noteOn"; time: number; note: number; velocity: number }
  | { type: "noteOff"; time: number; note: number };

/** Calls back for every event until the returned function is called. */
export type Listen = (onEvent: (event: EngineEvent) => void) => () => void;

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
export const details = () => invoke<string>("details");
export const openPage = (page: "microphoneSettings" | "loopMidi") => invoke<void>("open_page", { page });
export const strip = (on: boolean) => invoke<void>("strip", { on });
