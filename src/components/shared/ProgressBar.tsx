interface ProgressBarProps {
  percent: number | null; // null = indeterminate
  show: boolean;
}

export default function ProgressBar(props: ProgressBarProps) {
  return (
    <div
      class={`w-full h-1.5 bg-bg-surface rounded-full overflow-hidden transition-opacity ${
        props.show ? "opacity-100" : "opacity-0"
      }`}
    >
      {props.percent !== null ? (
        <div
          class="h-full bg-accent-blue rounded-full transition-[width] duration-300"
          style={{ width: `${Math.min(100, props.percent)}%` }}
        />
      ) : (
        <div class="h-full w-1/4 bg-accent-blue rounded-full animate-indeterminate" />
      )}
    </div>
  );
}
