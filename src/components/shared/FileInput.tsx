import Button from "./Button";

interface FileInputProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  onBrowse: () => void;
  placeholder?: string;
  extraButton?: { label: string; onClick: () => void };
}

export default function FileInput(props: FileInputProps) {
  return (
    <div class="mb-3">
      <label class="block text-accent-blue text-[13px] font-semibold mb-1">
        {props.label}
      </label>
      <div class="flex gap-2">
        <input
          type="text"
          class="flex-1 bg-bg-base text-text-primary text-[13px] border border-border rounded px-3 py-2 outline-none focus:border-accent-blue transition-colors"
          value={props.value}
          onInput={(e) => props.onChange(e.currentTarget.value)}
          placeholder={props.placeholder}
        />
        <Button onClick={props.onBrowse}>Browse</Button>
        {props.extraButton && (
          <Button onClick={props.extraButton.onClick} variant="primary">
            {props.extraButton.label}
          </Button>
        )}
      </div>
    </div>
  );
}
