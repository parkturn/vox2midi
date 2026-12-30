import { useCallback, useEffect, useRef, useState } from "react";
import { Choice } from "./Choice";
import * as engine from "./engine";
import type { Devices, EngineEvent, Instrument, Listen, Settings, Status } from "./engine";
import { LOOKS } from "./instruments";
import { KEYS, keyId } from "./music";
import { Playing } from "./Playing";
import { Setup, type Step } from "./Setup";
import { Stage } from "./Stage";

type Choices = Omit<Settings, "sound">;
const DEFAULTS: Choices = { microphone: null, output: null, key: 0, scale: "all", response: 50 };
const AUTOMATIC = "";

function saved<T>(name: string, fallback: T): T {
  try {
    return JSON.parse(localStorage.getItem(name) ?? "null") ?? fallback;
  } catch {
    return fallback;
  }
}
const save = (name: string, value: unknown) => localStorage.setItem(name, JSON.stringify(value));

export function App() {
  const [choices, setChoices] = useState<Choices>(() => ({ ...DEFAULTS, ...saved("settings", {}) }));
  const [look, setLook] = useState<Instrument>(() => saved("look", "keys"));
  const [step, setStep] = useState<Step | null>(() => (saved("setupDone", false) ? null : "hum"));
  const [inLive, setInLive] = useState<boolean>(() => saved("inLive", false));
  const [strip, setStrip] = useState<boolean>(() => step === null && saved("strip", false));
  const [setupSound, setSetupSound] = useState(true);
  const [playSound, setPlaySound] = useState(false);
  const [status, setStatus] = useState<Status | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [devices, setDevices] = useState<Devices>({ microphones: [], outputs: [], ownPort: "yes" });

  // Whatever is heard from the Live step on comes from Live.
  const soundOn = step === "hear" ? setupSound : step === null && playSound;
  const settings: Settings = { ...choices, sound: soundOn ? look : null };
  const wanted = JSON.stringify(settings);

  const listeners = useRef(new Set<(event: EngineEvent) => void>());
  const listen = useCallback<Listen>((onEvent) => {
    listeners.current.add(onEvent);
    return () => void listeners.current.delete(onEvent);
  }, []);
  const fail = useCallback((error: unknown) => setFailure(String(error)), []);
  const refresh = useCallback(() => void engine.devices().then(setDevices, fail), [fail]);

  const started = useRef(false);
  useEffect(() => {
    if (started.current) {
      engine.apply(JSON.parse(wanted)).catch(fail);
      return;
    }
    started.current = true;
    // Voice frames skip React: the stage draws them directly.
    const onEvent = (event: EngineEvent) => {
      if (event.type === "status") setStatus(event);
      listeners.current.forEach((listener) => listener(event));
    };
    engine.start(JSON.parse(wanted), onEvent).then(refresh, fail);
  }, [wanted, refresh, fail]);

  useEffect(() => void engine.strip(strip).catch(fail), [strip, fail]);

  function change(part: Partial<Choices>) {
    const next = { ...choices, ...part };
    setChoices(next);
    save("settings", next);
  }
  function showStrip(on: boolean) {
    setStrip(on);
    save("strip", on);
  }
  function finish(heardInLive: boolean) {
    setStep(null);
    save("setupDone", true);
    setInLive(heardInLive);
    save("inLive", heardInLive);
    if (heardInLive) showStrip(true);
  }

  // Keep a chosen device in the list while it is unplugged.
  const microphones = [{ id: AUTOMATIC, name: "System default" }, ...devices.microphones];
  if (choices.microphone && !microphones.some((m) => m.id === choices.microphone))
    microphones.push({ id: choices.microphone, name: "Not connected" });
  // Before a choice, say which one is listening.
  if (!choices.microphone && status?.microphone) microphones[0].name = status.microphone;
  const outputs = [
    { id: AUTOMATIC, name: devices.ownPort === "no" ? "First loopMIDI port" : "Vox2MIDI port" },
    ...devices.outputs.map((name) => ({ id: name, name })),
  ];
  if (choices.output && !devices.outputs.includes(choices.output)) outputs.push({ id: choices.output, name: choices.output });

  const delay = status?.microphoneDelayMs;
  const microphone = (
    <Choice
      label="Microphone"
      detail={delay && step === null ? `${Math.max(1, Math.round(delay))} ms delay` : undefined}
      options={microphones}
      value={choices.microphone ?? AUTOMATIC}
      onChange={(id) => change({ microphone: id || null })}
      onOpen={refresh}
    />
  );
  const key = (
    <Choice
      label="Key"
      options={KEYS}
      value={keyId(choices)}
      onChange={(id) => change(KEYS.find((k) => k.id === id)!.value)}
    />
  );
  // Microsoft asks apps to say so while its MIDI API is a preview.
  const preview = devices.ownPort === "preview" && !choices.output;

  return (
    <Stage
      mode={step ? "setup" : strip ? "strip" : "full"}
      look={LOOKS.findIndex((l) => l.id === look)}
      asleep={step === "hum"}
      settings={settings}
      listen={listen}
    >
      {step ? (
        <Setup
          step={step}
          go={setStep}
          finish={finish}
          listen={listen}
          status={status}
          failure={failure}
          ownPort={devices.ownPort}
          preview={preview}
          microphone={microphone}
          soundOn={setupSound}
          setSoundOn={setSetupSound}
        />
      ) : (
        <Playing
          strip={strip}
          showStrip={showStrip}
          problem={failure ?? status?.microphoneProblem ?? status?.outputProblem}
          look={look}
          setLook={(next) => {
            setLook(next);
            save("look", next);
          }}
          soundOn={playSound}
          setSoundOn={setPlaySound}
          connect={inLive ? undefined : () => setStep("live")}
          restart={() => setStep("hum")}
          response={choices.response}
          setResponse={(response) => change({ response })}
          keyChoice={key}
          microphone={microphone}
          output={
            <Choice
              label="Plays in"
              detail={preview ? "Microsoft preview" : undefined}
              options={outputs}
              value={choices.output ?? AUTOMATIC}
              onChange={(id) => change({ output: id || null })}
              onOpen={refresh}
            />
          }
        />
      )}
    </Stage>
  );
}
