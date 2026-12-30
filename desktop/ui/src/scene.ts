import type { Settings } from "./engine";
import { css, drawInstrument, LOOKS, mix } from "./instruments";
import { inKey, noteName } from "./music";
import type { Tape } from "./tape";

/** How bouncy the picture is, from 0 to 1. The system's reduced-motion setting makes it 0. */
const PLAYFUL = 1;

const LANES = 19; // semitones in view
const INK = "#1a2426";

export type View = { mode: "setup" | "full" | "strip"; look: number; asleep: boolean; settings: Settings };
type Scrap = { x: number; y: number; vx: number; vy: number; angle: number; spin: number; size: number; color: string };

const clamp = (x: number, low: number, high: number) => Math.max(low, Math.min(high, x));
/** Part of the way to go in this frame, for a movement that covers `speed` of it per second. */
const ease = (dt: number, speed: number) => Math.min(1, dt * speed);

/** The paper instrument that rides the voice, and the trail of notes behind it. */
export class Scene {
  /** Where the pointer is, from -1 to 1. The instrument leans toward it. */
  pointer = [0, 0];
  private time = 0;
  private warm = 0; // 1 while singing: the background takes its full color
  private center = 63.5;
  private y: number | null = null;
  private loud = 0;
  private look: number;
  private asleep: number;
  private bounce = 0;
  private speed = 0;
  private roll = 0;
  private lean = [0, 0];
  private keys = [0, 0, 0, 0, 0, 0, 0];
  private note: number | null = null;
  private scraps: Scrap[] = [];

  constructor(view: View) {
    this.look = view.look;
    this.asleep = view.asleep ? 1 : 0;
  }

  hop() {
    this.speed += 4.6;
  }

  draw(g: CanvasRenderingContext2D, background: HTMLElement, name: HTMLElement, tape: Tape, view: View, dt: number) {
    const play = matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : PLAYFUL;
    const { settings, mode } = view;
    const voice = tape.voice;
    this.time += dt * play;

    const awake = tape.live && tape.silence < 0.9;
    this.warm += ((awake ? 1 : 0) - this.warm) * ease(dt, awake ? 14 : 4);
    this.look += (view.look - this.look) * ease(dt, 7);
    if (Math.abs(view.look - this.look) < 0.002) this.look = view.look;
    const before = Math.floor(this.look);
    const after = Math.ceil(this.look);
    const shade = 0.18 + 0.82 * this.warm;
    const color = (look: number) => mix(LOOKS[look].quiet, LOOKS[look].singing, shade);
    background.style.backgroundColor = css(mix(color(before), color(after), this.look - before));

    const { clientWidth: w, clientHeight: h } = g.canvas;
    if (!w || !h) return;
    const ratio = Math.min(2, window.devicePixelRatio || 1);
    const [pw, ph] = [Math.round(w * ratio), Math.round(h * ratio)];
    if (g.canvas.width !== pw || g.canvas.height !== ph) [g.canvas.width, g.canvas.height] = [pw, ph];
    g.setTransform(ratio, 0, 0, ratio, 0, 0);
    g.clearRect(0, 0, w, h);

    // Follow the voice when it leaves the middle of the view.
    if (voice) {
      const slack = LANES / 2 - 4;
      this.center += (clamp(this.center, voice.pitch - slack, voice.pitch + slack) - this.center) * ease(dt, 8);
    }
    const small = mode === "strip";
    const setup = mode === "setup";
    const top = small ? 14 : h * 0.17;
    const bottom = small ? h - 14 : h * (setup ? 0.8 : 0.74);
    const floor = h * (setup ? 0.88 : 0.79);
    const lane = (bottom - top) / LANES;
    const yOf = (pitch: number) => (top + bottom) / 2 - (pitch - this.center) * lane;
    const radius = small ? 25 : Math.min(118, w * 0.13, h * 0.17);
    const right = small ? w - 46 : w * (setup ? 0.76 : 0.64);
    const left = setup ? w * 0.54 : 0; // the setup text is there
    const speed = small ? 64 : Math.max(90, (right - left) / (setup ? 2.4 : 7.5)); // pixels per second
    const xOf = (t: number) => right - (tape.now - t) * speed;

    this.move(tape, view, dt, play, { voice, yOf, rest: (top + bottom) / 2, small, right, radius });

    if (!small) {
      for (let n = Math.ceil(this.center - LANES / 2); n <= this.center + LANES / 2; n++) {
        if (!inKey(n, settings)) continue;
        const root = (((n - settings.key) % 12) + 12) % 12 === 0;
        g.fillStyle = `rgba(255,255,255,${root ? 0.3 : 0.13})`;
        g.beginPath();
        g.roundRect(left || -20, yOf(n) - lane / 2 + 1.5, right - (left || -20), lane - 3, lane / 2);
        g.fill();
      }
    }

    g.save();
    g.beginPath();
    g.rect(left, 0, w, small ? h : bottom + lane); // a misheard low pitch stays out of the controls
    g.clip();
    const thick = small ? 5 : Math.max(8, lane - 3);
    g.fillStyle = INK;
    for (const { note, from, to } of tape.blocks) {
      const end = xOf(to ?? tape.now);
      const fresh = Math.max(0, 1 - (tape.now - from) * 6) * 0.7 * play;
      const height = thick * (1 + fresh);
      g.beginPath();
      g.roundRect(xOf(from), yOf(note) - height / 2, Math.max(thick * 0.9, end - xOf(from) - 1.5), height, height / 2);
      g.fill();
    }
    if (!small) this.line(g, tape, xOf, yOf, "rgba(255,255,255,.9)", 4.2, 3);
    this.line(g, tape, xOf, yOf, LOOKS[view.look].line, small ? 1 : 1.6, small ? 1 : 3);
    g.restore();

    this.fall(g, dt, floor);
    for (let i = before; i <= after; i++) {
      const x = right + (i - this.look) * w * (small ? 0.5 : 0.62) - this.lean[0] * (small ? 3 : 14);
      const y = this.y! - this.lean[1] * (small ? 1 : 8) + this.asleep * radius * 0.35;
      const stretch = clamp(-this.rise / (small ? 700 : 2600) + this.bounce * 0.9 + (voice ? this.loud * 0.14 : 0), -0.22, 0.4) * play - this.asleep * 0.45;
      const stretchX = 1 / Math.sqrt(1 + stretch);
      if (!small) this.shadow(g, x - this.lean[0] * 10, floor, radius * stretchX, clamp((floor - y) / h, 0, 1));
      drawInstrument(g, LOOKS[i], {
        x,
        y,
        radius: radius * LOOKS[i].size,
        stretchX,
        stretchY: 1 + stretch,
        roll: this.roll,
        turn: LOOKS[i].turn + this.lean[0] * 0.5 + (Math.sin(this.time * 0.6) * 0.12 + (voice ? Math.sin(this.time * 5) * 0.06 * this.loud : 0)) * play,
        tilt: 0.3 - this.lean[1] * 0.3,
        loud: this.loud * play,
        time: this.time,
        keys: this.keys,
      });
    }

    // The note's name grows wider with a louder voice.
    const latest = tape.blocks.at(-1);
    name.textContent = latest ? noteName(latest.note, settings) : small ? "Hum" : "";
    name.style.fontVariationSettings = `"wdth" ${Math.round(68 + 57 * this.loud)}, "wght" ${Math.round(620 + 230 * this.loud)}`;
    if (small) {
      Object.assign(name.style, { left: "", top: "", fontSize: "", opacity: "" });
    } else {
      Object.assign(name.style, {
        left: `${right + radius * (setup ? 1.05 : 0.8)}px`,
        top: `${clamp(this.y!, 90, h - 190)}px`,
        fontSize: `${clamp(w * 0.145 * (setup ? 0.5 : 1), 40, 190)}px`,
        opacity: `${0.3 + 0.7 * this.warm}`,
      });
    }
  }

  private rise = 0; // pixels per second, down is positive

  /** The instrument follows the voice at once, and springs up on every new note. */
  private move(
    tape: Tape,
    view: View,
    dt: number,
    play: number,
    { voice, yOf, rest, small, right, radius }: { voice: Tape["voice"]; yOf: (pitch: number) => number; rest: number; small: boolean; right: number; radius: number },
  ) {
    // Asleep, it stirs with any sound.
    const loud = voice ? voice.loud : view.asleep && tape.live ? tape.loud * 0.6 : 0;
    this.loud += (loud - this.loud) * ease(dt, loud > this.loud ? 24 : 7);
    const target = voice ? yOf(voice.pitch) : rest + Math.sin(this.time * 1.5) * (small ? 2 : 9) * play;
    const was = (this.y ??= target);
    this.y += (target - was) * ease(dt, voice ? 30 : 3.2);
    this.rise = (this.y - was) / Math.max(dt, 0.001);

    const note = tape.held;
    if (note !== null && note !== this.note) {
      this.speed += 4.6 * play;
      if (!small && play && !view.asleep) this.throwScraps(right, this.y - radius * 0.7, radius, view.look);
    }
    this.note = note;
    // The horn has two valves, the keyboard seven keys.
    const pressed = note === null ? -1 : note % (LOOKS[view.look].id === "lead" ? 2 : 7);
    this.keys = this.keys.map((key, i) => (i === pressed ? play : key * Math.exp(-dt * 7)));

    this.speed += (-190 * this.bounce - 13 * this.speed) * dt;
    this.bounce += this.speed * dt;
    const asleep = view.asleep && !voice ? 1 - 0.5 * this.loud : 0;
    this.asleep += (asleep - this.asleep) * ease(dt, 6);
    const roll = ((voice ? clamp(this.rise / 1800, -0.35, 0.35) : 0) + Math.sin(this.time * 1.1) * 0.05) * play;
    this.roll += (roll - this.roll) * ease(dt, 9);
    this.lean = this.lean.map((lean, i) => lean + (this.pointer[i] * play - lean) * ease(dt, 5));
  }

  private throwScraps(x: number, y: number, radius: number, look: number) {
    for (let i = 0; i < 4; i++) {
      this.scraps.push({
        x: x + (Math.random() - 0.5) * radius,
        y,
        vx: (Math.random() - 0.35) * 260,
        vy: -180 - Math.random() * 260,
        angle: Math.random() * 6,
        spin: (Math.random() - 0.5) * 12,
        size: 7 + Math.random() * 9,
        color: css(LOOKS[look][i % 2 ? "a" : "b"][1 + (i % 2)]),
      });
    }
  }

  private fall(g: CanvasRenderingContext2D, dt: number, floor: number) {
    this.scraps = this.scraps.filter((s) => s.y < floor);
    for (const s of this.scraps) {
      s.vy += 620 * dt;
      s.x += s.vx * dt;
      s.y += s.vy * dt;
      s.angle += s.spin * dt;
      g.save();
      g.translate(s.x, s.y);
      g.rotate(s.angle);
      g.scale(1, Math.cos(s.angle * 1.7));
      g.fillStyle = s.color;
      g.beginPath();
      g.moveTo(-s.size, s.size * 0.7);
      g.lineTo(s.size, s.size * 0.5);
      g.lineTo(0, -s.size);
      g.fill();
      g.restore();
    }
  }

  private shadow(g: CanvasRenderingContext2D, x: number, y: number, radius: number, height: number) {
    const size = radius * (1.1 + 0.5 * height);
    const fade = g.createRadialGradient(0, 0, 0, 0, 0, size);
    fade.addColorStop(0, `rgba(40,20,20,${0.36 - 0.3 * height})`);
    fade.addColorStop(1, "rgba(40,20,20,0)");
    g.save();
    g.translate(x, y);
    g.scale(1, 0.16);
    g.fillStyle = fade;
    g.beginPath();
    g.arc(0, 0, size, 0, 7);
    g.fill();
    g.restore();
  }

  /** The voice, thicker where it is louder. */
  private line(g: CanvasRenderingContext2D, tape: Tape, xOf: (t: number) => number, yOf: (p: number) => number, color: string, thin: number, extra: number) {
    g.strokeStyle = color;
    g.lineCap = g.lineJoin = "round";
    let previous: { t: number; pitch: number | null } | null = null;
    let width = 0;
    let open = false;
    for (const point of tape.points) {
      // A voice can't leap between two frames, so a big jump is a misheard octave.
      const joined = point.pitch !== null && previous?.pitch != null && Math.abs(point.pitch - previous.pitch) < 5;
      const next = Math.round((thin + point.loud * extra) * 4) / 4;
      if (open && (!joined || next !== width)) {
        g.stroke();
        open = false;
      }
      if (joined) {
        if (!open) {
          g.lineWidth = width = next;
          g.beginPath();
          g.moveTo(xOf(previous!.t), yOf(previous!.pitch!));
          open = true;
        }
        g.lineTo(xOf(point.t), yOf(point.pitch!));
      }
      previous = point;
    }
    if (open) g.stroke();
  }
}
