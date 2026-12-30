import { Slider } from "@base-ui/react/slider";
import { useCallback, useEffect, useRef, useState } from "react";
import * as engine from "./engine";
import type { Devices, EngineEvent, Settings, Status } from "./engine";
import { KEYS, keyId } from "./music";
import { Picker } from "./Picker";
import { Stage } from "./Stage";

const DEFAULTS: Settings = { microphone: null, output: null, key: 0, scale: "all", response: 50 };
const AUTOMATIC = "";

function savedSettings(): Settings {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem("settings") ?? "{}") };
  } catch {
    return DEFAULTS;
  }
}

export function App() {
  const [settings, setSettings] = useState(savedSettings);
  const [status, setStatus] = useState<Status | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [devices, setDevices] = useState<Devices>({ microphones: [], outputs: [], ownPort: "yes" });
  const onStage = useRef<(event: EngineEvent) => void>(() => {});

  const listen = useCallback((onEvent: (event: EngineEvent) => void) => {
    onStage.current = onEvent;
    return () => void (onStage.current = () => {});
  }, []);
  const refresh = useCallback(() => {
    engine.devices().then(setDevices, (error) => setFailure(String(error)));
  }, []);

  useEffect(() => {
    // Voice frames skip React: the stage draws them directly.
    const onEvent = (event: EngineEvent) => (event.type === "status" ? setStatus(event) : onStage.current(event));
    engine.start(savedSettings(), onEvent).then(refresh, (error) => setFailure(String(error)));
  }, [refresh]);

  function change(part: Partial<Settings>) {
    const next = { ...settings, ...part };
    setSettings(next);
    localStorage.setItem("settings", JSON.stringify(next));
    engine.apply(next).catch((error) => setFailure(String(error)));
  }

  // Keep a chosen device in the list while it is unplugged.
  const microphones = [{ id: AUTOMATIC, name: "System default" }, ...devices.microphones];
  if (settings.microphone && !microphones.some((m) => m.id === settings.microphone))
    microphones.push({ id: settings.microphone, name: "Not connected" });
  const outputs = [
    { id: AUTOMATIC, name: devices.ownPort === "no" ? "First loopMIDI port" : "Vox2MIDI port" },
    ...devices.outputs.map((name) => ({ id: name, name })),
  ];
  if (settings.output && !devices.outputs.includes(settings.output))
    outputs.push({ id: settings.output, name: settings.output });

  const problems = [failure, status?.microphoneProblem, status?.outputProblem].filter(Boolean);
  const delay = status?.microphoneDelayMs;

  return (
    <main>
      <header>
        <Picker
          label="Snap to"
          options={KEYS}
          value={keyId(settings)}
          onChange={(id) => change(KEYS.find((k) => k.id === id)!.value)}
        />
        <Slider.Root
          className="field"
          value={settings.response}
          onValueChange={(value) => change({ response: value as number })}
        >
          <Slider.Label className="label">Response</Slider.Label>
          <div className="slider">
            <span>Quick</span>
            <Slider.Control className="control">
              <Slider.Track className="track">
                <Slider.Thumb className="thumb" />
              </Slider.Track>
            </Slider.Control>
            <span>Steady</span>
          </div>
        </Slider.Root>
        <Picker
          label="Microphone"
          detail={delay ? `${Math.max(1, Math.round(delay))} ms delay` : undefined}
          options={microphones}
          value={settings.microphone ?? AUTOMATIC}
          onChange={(id) => change({ microphone: id || null })}
          onOpen={refresh}
        />
        <Picker
          label="Plays in"
          // Microsoft asks apps to say so while its MIDI API is a preview.
          detail={devices.ownPort === "preview" && !settings.output ? "Microsoft preview" : undefined}
          options={outputs}
          value={settings.output ?? AUTOMATIC}
          onChange={(id) => change({ output: id || null })}
          onOpen={refresh}
        />
      </header>
      <section>
        <Stage settings={settings} listen={listen} />
        <div className="problems" role="status">
          {problems.map((problem) => (
            <p key={problem}>{problem}</p>
          ))}
        </div>
      </section>
    </main>
  );
}
