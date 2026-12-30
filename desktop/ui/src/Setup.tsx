import { useEffect, useState, type ReactNode } from "react";
import { details, openPage, type Devices, type Listen, type Status } from "./engine";
import { noteName } from "./music";

export type Step = "hum" | "hear" | "live" | "done";

const WAKE_S = 1; // of voice, with or without gaps
const WAIT_S = 8;
const SOFT = 0.004; // louder than a quiet room

type Props = {
  step: Step;
  go: (step: Step) => void;
  finish: (heardInLive: boolean) => void;
  listen: Listen;
  status: Status | null;
  failure: string | null;
  ownPort: Devices["ownPort"];
  preview: boolean;
  microphone: ReactNode;
  soundOn: boolean;
  setSoundOn: (on: boolean) => void;
};

export function Setup(props: Props) {
  const { step, go } = props;
  return (
    <div className="words">
      {step === "hum" && <Hum {...props} />}
      {step === "hear" && <Hear {...props} />}
      {step === "live" && <Live {...props} />}
      {step === "done" && (
        <>
          <h1>You're playing Live</h1>
          <p>Arm any MIDI track in Live to play it with your voice.</p>
          <button onClick={() => props.finish(true)}>Start playing</button>
        </>
      )}
      {step !== "hum" && (
        <button className="back" onClick={() => go(step === "hear" ? "hum" : step === "live" ? "hear" : "live")}>
          Back
        </button>
      )}
    </div>
  );
}

function Hum({ go, listen, status, failure, microphone }: Props) {
  const [hint, setHint] = useState<"nothing" | "unclear" | null>(null);

  useEffect(() => {
    let voiced = 0;
    let waited = 0;
    let noisy = 0;
    let before: number | null = null;
    return listen((event) => {
      if (event.type !== "voice") return;
      for (const { time, pitch, level } of event.frames) {
        const step = before === null ? 0 : time - before;
        before = time;
        waited += step;
        if (pitch !== null) {
          voiced += step;
          waited = noisy = 0;
          setHint(null);
        } else if (level > SOFT) noisy += step;
      }
      if (voiced >= WAKE_S) go("hear");
      else if (waited >= WAIT_S) setHint(noisy > 1 ? "unclear" : "nothing");
    });
  }, [listen, go]);

  const problem = failure ?? status?.microphoneProblem;
  const hints = {
    nothing: "Nothing yet? Check that this is the right microphone.",
    unclear: "I can hear something. Hold one steady note, a bit closer to the microphone.",
  };
  return (
    <>
      <h1>Hum to wake it up</h1>
      <p role="status">{problem ?? (hint ? hints[hint] : "Hold one comfortable note for a second.")}</p>
      {problem && /Win|Mac/.test(navigator.platform) && (
        <button onClick={() => openPage("microphoneSettings")}>Open microphone settings</button>
      )}
      {microphone}
    </>
  );
}

function Hear({ go, finish, status, soundOn, setSoundOn }: Props) {
  // With no headphones or speakers there is nothing to hear.
  const silent = soundOn && status !== null && !status.sound;
  return (
    <>
      <h1>{silent ? "It follows your voice" : "It sings what you hum"}</h1>
      <p>{silent ? "Try a tune. Go high, go low, go loud." : "Put headphones on and try a tune. Go high, go low, go loud."}</p>
      <div className="row">
        <button onClick={() => go("live")}>Connect Ableton Live</button>
        <button className="light" onClick={() => setSoundOn(!soundOn)}>
          {soundOn ? "Turn sound off" : "Turn sound on"}
        </button>
      </div>
      <button className="link" onClick={() => finish(false)}>
        Set up Live later
      </button>
    </>
  );
}

function Live({ go, listen, status, ownPort, preview }: Props) {
  const [stuck, setStuck] = useState(false);
  const [sending, setSending] = useState<number | null>(null);
  const [facts, setFacts] = useState("");
  useEffect(() => void (stuck && details().then(setFacts, (error) => setFacts(String(error)))), [stuck]);
  useEffect(() => listen((event) => event.type === "noteOn" && setSending(event.note)), [listen]);

  if (!status?.output && (ownPort !== "yes" || status?.outputProblem)) {
    const noPort = ownPort === "no";
    return (
      <>
        <h1>Live needs a way in</h1>
        <p>
          {noPort
            ? "This version of Windows can't make a MIDI port for us. Install loopMIDI, add a port named Vox2MIDI, and leave it running."
            : status?.outputProblem}
          {noPort && <small>{status?.outputProblem}</small>}
        </p>
        {noPort && <button onClick={() => openPage("loopMidi")}>Get loopMIDI</button>}
        <p className="strong" role="status">
          Waiting for the port.
        </p>
      </>
    );
  }
  return (
    <>
      <h1>Introduce it to Live</h1>
      {stuck ? (
        <>
          <p className="strong" role="status">
            {sending === null
              ? "Hum, and I'll show the note I send."
              : `Sending ${noteName(sending, { key: 0, scale: "all" })} to ${status?.output ?? "Vox2MIDI"}`}
          </p>
          <ol>
            <li>Is Track on for Vox2MIDI? If it isn't listed, close Live and open it again.</li>
            <li>Is the track's arm button lit, with an instrument on the track?</li>
            <li>Does the track's MIDI From say All Ins or Vox2MIDI?</li>
          </ol>
          <small className="facts">{facts}</small>
        </>
      ) : (
        <ol>
          <li>In Live, open Settings, then Link, Tempo &amp; MIDI.</li>
          <li>
            Find the Vox2MIDI input and turn on Track.
            {preview && <small>Leave Vox2MIDI App Side off. That one is ours.</small>}
          </li>
          <li>Put an instrument on a MIDI track and arm it.</li>
        </ol>
      )}
      <p className="strong">Now hum. Do you hear it in Live?</p>
      <div className="row">
        <button onClick={() => go("done")}>I hear it</button>
        <button className="light" onClick={() => setStuck(!stuck)}>
          {stuck ? "Show the steps" : "Not yet"}
        </button>
      </div>
      {preview && <small>The Vox2MIDI port uses a Microsoft preview.</small>}
    </>
  );
}
