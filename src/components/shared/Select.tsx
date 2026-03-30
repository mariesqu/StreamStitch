import { For } from "solid-js";

interface SelectProps<T extends string> {
  value: T;
  options: { label: string; value: T }[];
  onChange: (value: T) => void;
  disabled?: boolean;
}

export default function Select<T extends string>(props: SelectProps<T>) {
  return (
    <select
      class="bg-bg-elevated text-text-secondary text-[13px] border border-border rounded px-2 py-1 outline-none cursor-pointer"
      value={props.value}
      onChange={(e) => props.onChange(e.currentTarget.value as T)}
      disabled={props.disabled}
    >
      <For each={props.options}>
        {(option) => <option value={option.value}>{option.label}</option>}
      </For>
    </select>
  );
}
