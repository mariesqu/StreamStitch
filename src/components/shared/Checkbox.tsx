interface CheckboxProps {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}

export default function Checkbox(props: CheckboxProps) {
  return (
    <label class="flex items-center gap-2 cursor-pointer py-1 select-none">
      <div
        class={`w-4 h-4 rounded border flex items-center justify-center transition-colors ${
          props.checked
            ? "bg-accent-blue border-accent-blue"
            : "border-border bg-bg-base"
        }`}
        onClick={() => props.onChange(!props.checked)}
      >
        {props.checked && (
          <svg class="w-3 h-3 text-white" viewBox="0 0 12 12" fill="none">
            <path
              d="M2 6L5 9L10 3"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        )}
      </div>
      <span
        class="text-text-secondary text-[13px]"
        onClick={() => props.onChange(!props.checked)}
      >
        {props.label}
      </span>
    </label>
  );
}
