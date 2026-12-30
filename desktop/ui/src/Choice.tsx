type Option = { id: string; name: string };
type Props = {
  label: string;
  detail?: string;
  options: Option[];
  value: string;
  onChange: (id: string) => void;
  onOpen?: () => void;
};

/** A menu. The system draws it, so it can open outside the small strip window. */
export function Choice({ label, detail, options, value, onChange, onOpen }: Props) {
  return (
    <label className="field">
      <span>
        {label}
        {detail && <small>{detail}</small>}
      </span>
      <select value={value} onChange={(e) => onChange(e.target.value)} onFocus={onOpen}>
        {options.map((o) => (
          <option key={o.id} value={o.id}>
            {o.name}
          </option>
        ))}
      </select>
    </label>
  );
}
