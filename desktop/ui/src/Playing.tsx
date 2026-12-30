import type { ReactNode } from "react";
import type { Instrument } from "./engine";
import { LOOKS } from "./instruments";

type Props = {
  strip: boolean;
  showStrip: (on: boolean) => void;
  problem?: string | null;
  look: Instrument;
  setLook: (look: Instrument) => void;
  soundOn: boolean;
  setSoundOn: (on: boolean) => void;
  connect?: () => void;
  restart: () => void;
  response: number;
  setResponse: (response: number) => void;
  keyChoice: ReactNode;
  microphone: ReactNode;
  output: ReactNode;
};

export function Playing(props: Props) {
  const { strip, showStrip, problem, look, soundOn, connect, response } = props;
  if (strip)
    return (
      <div className="controls">
        {problem && <p className="problem" role="status">{problem}</p>}
        {props.keyChoice}
        <button className="light" onClick={() => showStrip(false)}>
          Expand
        </button>
      </div>
    );
  return (
    <div className="playing">
      <nav>
        {LOOKS.map(({ id, name }) => (
          <button key={id} className="look" aria-pressed={id === look} onClick={() => props.setLook(id)}>
            {name}
          </button>
        ))}
        <button className="link" onClick={() => showStrip(true)}>
          Shrink to strip
        </button>
      </nav>
      <footer>
        {problem && <p className="problem" role="status">{problem}</p>}
        <div className="controls">
          {connect && <button onClick={connect}>Connect Ableton Live</button>}
          <button className="light" aria-pressed={soundOn} onClick={() => props.setSoundOn(!soundOn)}>
            Built-in sound {soundOn ? "on" : "off"}
          </button>
          {props.keyChoice}
          <label className="field">
            <span>Response</span>
            <span className="slider">
              Quick
              <input type="range" min="0" max="100" value={response} onChange={(e) => props.setResponse(+e.target.value)} />
              Steady
            </span>
          </label>
          {props.microphone}
          {props.output}
        </div>
        <button className="link" onClick={props.restart}>
          Run setup again
        </button>
      </footer>
    </div>
  );
}
