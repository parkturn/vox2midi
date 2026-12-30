import type { EngineEvent } from "./engine";

const KEEP_S = 16;
const REST_S = 1.3; // the picture waits after this much silence

export type Point = { t: number; pitch: number | null; loud: number };
export type Block = { note: number; from: number; to: number | null };

/** Loudness from 0 (too soft to play) to 1 (loud). */
const loudness = (level: number) => Math.min(1, Math.max(0, (20 * Math.log10(level + 1e-9) + 48) / 34));

/** What the picture shows. Its clock stops while nobody sings, so silence takes no room. */
export class Tape {
  now = 0;
  points: Point[] = [];
  blocks: Block[] = [];
  silence = Infinity;
  loud = 0; // of the latest sound, voice or not
  private heard = 0; // engine time of the last frame
  private seen = 0; // when it arrived

  add(event: EngineEvent) {
    if (event.type === "voice") {
      for (const { time, pitch, level } of event.frames) {
        const step = Math.max(0, time - this.heard);
        this.heard = time;
        this.loud = loudness(level);
        this.silence = pitch === null ? this.silence + step : 0;
        if (this.silence > REST_S) continue;
        this.now += step;
        this.points.push({ t: this.now, pitch, loud: this.loud });
      }
      this.seen = performance.now();
      const start = this.now - KEEP_S;
      while (this.points.length && this.points[0].t < start) this.points.shift();
      this.blocks = this.blocks.filter((b) => (b.to ?? this.now) > start);
    } else if (event.type === "noteOn") {
      this.blocks.push({ note: event.note, from: this.at(event.time), to: null });
    } else if (event.type === "noteOff") {
      const held = this.blocks.findLast((b) => b.to === null);
      if (held) held.to = this.at(event.time);
    }
  }

  // Notes arrive just ahead of the voice frames around them.
  private at = (time: number) => this.now + (time - this.heard);

  get live() {
    return performance.now() - this.seen < 500;
  }

  /** The voice right now, or null in silence. */
  get voice() {
    const last = this.points.at(-1);
    return this.live && this.silence < 0.05 && last && last.pitch !== null ? { pitch: last.pitch, loud: last.loud } : null;
  }

  get held() {
    const last = this.blocks.at(-1);
    return last?.to === null ? last.note : null;
  }
}
