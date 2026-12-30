import { useEffect, useRef, type ReactNode } from "react";
import type { Listen } from "./engine";
import { Scene, type View } from "./scene";
import { Tape } from "./tape";

type Props = View & { listen: Listen; children: ReactNode };

/** Draws the voice behind whatever the screen shows, and stays the same from screen to screen. */
export function Stage({ listen, children, ...view }: Props) {
  const stage = useRef<HTMLDivElement>(null);
  const name = useRef<HTMLSpanElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const scene = useRef<Scene>(null);
  const current = useRef(view);
  current.current = view;

  useEffect(() => {
    const tape = new Tape();
    const picture = (scene.current = new Scene(current.current));
    const stop = listen((event) => tape.add(event));
    const g = canvas.current!.getContext("2d")!;
    let last = performance.now();
    let frame = requestAnimationFrame(function draw(time) {
      frame = requestAnimationFrame(draw);
      const dt = Math.min(0.05, Math.max(0, (time - last) / 1000));
      last = time;
      picture.draw(g, stage.current!, name.current!, tape, current.current, dt);
    });
    return () => {
      cancelAnimationFrame(frame);
      stop();
    };
  }, [listen]);

  // The strip has no title bar, so its picture moves the window.
  const drag = view.mode === "strip" ? { "data-tauri-drag-region": true } : {};
  return (
    <div
      ref={stage}
      className={`stage ${view.mode}`}
      onPointerMove={(e) => {
        scene.current!.pointer = [(e.clientX / innerWidth) * 2 - 1, (e.clientY / innerHeight) * 2 - 1];
      }}
      {...drag}
    >
      <span ref={name} className="note" aria-hidden="true" {...drag} />
      <canvas
        ref={canvas}
        role="img"
        aria-label="A folded-paper instrument that rises and falls with your voice, leaving the notes behind it"
        onPointerDown={() => view.mode !== "strip" && scene.current!.hop()}
        {...drag}
      />
      {children}
    </div>
  );
}
