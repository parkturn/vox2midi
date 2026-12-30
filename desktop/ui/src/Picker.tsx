import { Select } from "@base-ui/react/select";

type Option = { id: string; name: string };
type Props = {
  label: string;
  detail?: string;
  options: Option[];
  value: string;
  onChange: (id: string) => void;
  onOpen?: () => void;
};

export function Picker({ label, detail, options, value, onChange, onOpen }: Props) {
  return (
    <div className="field">
      <Select.Root
        items={options.map((o) => ({ value: o.id, label: o.name }))}
        value={value}
        onValueChange={(id) => id !== null && onChange(id)}
        onOpenChange={(open) => open && onOpen?.()}
      >
        <Select.Label className="label">
          {label}
          {detail && <span className="detail">{detail}</span>}
        </Select.Label>
        <Select.Trigger className="trigger">
          <Select.Value className="value" />
          <Select.Icon className="chevron" />
        </Select.Trigger>
        <Select.Portal>
          <Select.Positioner sideOffset={4} alignItemWithTrigger={false} className="positioner">
            <Select.Popup className="popup">
              {options.map((o) => (
                <Select.Item key={o.id} value={o.id} className="item">
                  <Select.ItemText>{o.name}</Select.ItemText>
                </Select.Item>
              ))}
            </Select.Popup>
          </Select.Positioner>
        </Select.Portal>
      </Select.Root>
    </div>
  );
}
