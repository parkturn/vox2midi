import { useEffect, useRef } from "react";
import type { EngineEvent } from "./engine";
import { inKey, noteName } from "./music";
import type { Settings } from "./engine";

const LANES = 19; // semitones in view
const KEEP_S = 16;
const REST_S = 1.3; // the picture waits after this much silence
const QUIET = [201, 208, 208];
const SINGING = [246, 201, 69];

type Point = { t: number; pitch: number | null };
type Block = { note: number; from: number; to: number | null };

/** What the picture shows. Its clock stops while nobody sings, so silence takes no room. */
class Tape {
  now = 0;
  points: Point[] = [];
  blocks: Block[] = [];
  silence = Infinity;
  private heard = 0; // engine time of the last frame
  private seen = 0; // when it arrived

  add(event: EngineEvent) {
    if (event.type === "voice") {
      for (const { time, pitch } of event.frames) {
        const step = Math.max(0, time - this.heard);
        this.heard = time;
        this.silence = pitch === null ? this.silence + step : 0;
        if (this.silence > REST_S) continue;
        this.now += step;
        this.points.push({ t: this.now, pitch });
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

  get singing() {
    return this.silence < 0.9 && performance.now() - this.seen < 500;
  }
}

type Props = { settings: Settings; listen: (onEvent: (event: EngineEvent) => void) => () => void };

export function Stage({ settings, listen }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const key = useRef(settings);
  key.current = settings;

  useEffect(() => {
    const tape = new Tape();
    const stop = listen((event) => tape.add(event));
    const g = canvas.current!.getContext("2d")!;
    let warm = 0;
    let center = 60;
    let nameY: number | null = null;
    let last = performance.now();
    let frame = requestAnimationFrame(function draw(time) {
      frame = requestAnimationFrame(draw);
      const dt = Math.min(0.05, Math.max(0, (time - last) / 1000));
      last = time;
      const { clientWidth: w, clientHeight: h } = g.canvas;
      if (!w || !h) return;
      const ratio = window.devicePixelRatio || 1;
      const [pw, ph] = [Math.round(w * ratio), Math.round(h * ratio)];
      if (g.canvas.width !== pw || g.canvas.height !== ph) [g.canvas.width, g.canvas.height] = [pw, ph];
      g.setTransform(ratio, 0, 0, ratio, 0, 0);

      warm += ((tape.singing ? 1 : 0) - warm) * Math.min(1, dt * (tape.singing ? 14 : 4));
      g.fillStyle = `rgb(${QUIET.map((c, i) => Math.round(c + (SINGING[i] - c) * warm)).join()})`;
      g.fillRect(0, 0, w, h);

      // Follow the voice when it leaves the middle of the view.
      const pitch = tape.points.at(-1)?.pitch;
      if (pitch != null) {
        const slack = LANES / 2 - 4;
        const target = Math.min(Math.max(center, pitch - slack), pitch + slack);
        center += (target - center) * Math.min(1, dt * 8);
      }
      const lane = h / LANES;
      const y = (p: number) => h / 2 - (p - center) * lane;
      const nameWidth = Math.min(210, w * 0.27);
      const right = w - nameWidth;
      const speed = Math.max(90, right / 8.5); // pixels per second
      const x = (t: number) => right - (tape.now - t) * speed;

      for (let n = Math.floor(center - LANES / 2); n <= center + LANES / 2 + 1; n++) {
        if (!inKey(n, key.current)) continue;
        const root = (((n - key.current.key) % 12) + 12) % 12 === 0;
        g.fillStyle = `rgba(255,255,255,${root ? 0.36 : 0.17})`;
        g.fillRect(0, y(n) - lane / 2 + 1, w, lane - 2);
      }

      g.fillStyle = "#1a2426";
      for (const { note, from, to } of tape.blocks) {
        const end = x(to ?? tape.now);
        g.beginPath();
        g.roundRect(x(from), y(note) - lane / 2 + 1.5, Math.max(3, end - x(from) - 1.5), lane - 3, 3);
        g.fill();
      }

      g.beginPath();
      let previous: number | null = null;
      for (const { t, pitch } of tape.points) {
        // A voice can't leap between two frames, so a big jump is a misheard octave.
        if (pitch !== null && previous !== null && Math.abs(pitch - previous) < 5) g.lineTo(x(t), y(pitch));
        else if (pitch !== null) g.moveTo(x(t), y(pitch));
        previous = pitch;
      }
      if (!tape.points.length) {
        g.moveTo(0, h / 2);
        g.lineTo(right, h / 2);
      }
      g.lineCap = g.lineJoin = "round";
      g.strokeStyle = "rgba(255,255,255,.85)";
      g.lineWidth = 6;
      g.stroke();
      g.strokeStyle = "#b3201a";
      g.lineWidth = 3;
      g.stroke();

      const latest = tape.blocks.at(-1);
      if (latest) {
        const size = nameWidth * 0.4;
        const target = Math.max(size * 0.7, Math.min(h - size * 0.7, y(latest.note)));
        nameY = nameY === null ? target : nameY + (target - nameY) * Math.min(1, dt * 22);
        g.globalAlpha = 0.28 + 0.72 * warm;
        g.fillStyle = "#1a2426";
        g.font = `800 ${Math.round(size)}px "Archivo Variable", sans-serif`;
        g.textBaseline = "middle";
        g.fillText(noteName(latest.note, key.current), right + 14, nameY);
        g.globalAlpha = 1;
      }
    });
    return () => {
      cancelAnimationFrame(frame);
      stop();
    };
  }, [listen]);

  return <canvas ref={canvas} role="img" aria-label="Your voice as a line, with the notes it becomes" />;
}
