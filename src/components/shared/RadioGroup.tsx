import { For } from "solid-js";

interface RadioGroupProps<T extends string> {
  label: string;
  value: T;
  options: { label: string; value: T }[];
  onChange: (value: T) => void;
}

export default function RadioGroup<T extends string>(props: RadioGroupProps<T>) {
  return (
    <div class="flex items-center gap-1 py-1">
      <span class="text-text-secondary text-[13px] w-16 shrink-0">
        {props.label}
      </span>
      <div class="flex gap-1">
        <For each={props.options}>
          {(option) => (
            <button
              class={`px-3 py-1 rounded text-[13px] cursor-pointer transition-colors duration-100 ${
                props.value === option.value
                  ? "bg-accent-blue/20 text-accent-blue border border-accent-blue/40"
                  : "bg-bg-elevated text-text-secondary border border-transparent hover:text-text-primary"
              }`}
              onClick={() => props.onChange(option.value)}
            >
              {option.label}
            </button>
          )}
        </For>
      </div>
    </div>
  );
}
