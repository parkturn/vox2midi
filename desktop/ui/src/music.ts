import type { Settings } from "./engine";

const SHARPS = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const FLATS = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
const STEPS = { major: [0, 2, 4, 5, 7, 9, 11], minor: [0, 2, 3, 5, 7, 8, 10] };
// Keys that are normally written with flats.
const FLAT_KEYS = { major: [5, 10, 3, 8, 1], minor: [2, 7, 0, 5, 10, 3] };

type Key = Pick<Settings, "key" | "scale">;

const spelling = ({ key, scale }: Key) => (scale !== "all" && FLAT_KEYS[scale].includes(key) ? FLATS : SHARPS);

/** Named as in Live, where middle C (60) is C3. */
export const noteName = (note: number, key: Key) => spelling(key)[note % 12] + (Math.floor(note / 12) - 2);

export const inKey = (note: number, { key, scale }: Key) =>
  scale !== "all" && STEPS[scale].includes((((note - key) % 12) + 12) % 12);

export const keyId = ({ key, scale }: Key) => (scale === "all" ? "all" : `${scale} ${key}`);

export const KEYS: { id: string; name: string; value: Key }[] = [
  { id: "all", name: "Every note", value: { key: 0, scale: "all" } },
  ...(["major", "minor"] as const).flatMap((scale) =>
    SHARPS.map((_, key) => {
      const value = { key, scale };
      return { id: keyId(value), name: `${spelling(value)[key]} ${scale}`, value };
    }),
  ),
];
