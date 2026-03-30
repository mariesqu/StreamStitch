import { createEffect, For, onCleanup } from "solid-js";
import { logLines } from "../../lib/store";

export default function LogOutput() {
  let containerRef: HTMLDivElement | undefined;

  createEffect(() => {
    // Auto-scroll when new lines are added
    const lines = logLines();
    if (lines.length > 0 && containerRef) {
      containerRef.scrollTop = containerRef.scrollHeight;
    }
  });

  const lineClass = (line: string) => {
    const lower = line.toLowerCase();
    if (lower.includes("error") || lower.includes("failed") || lower.includes("fatal")) {
      return "text-accent-red";
    }
    if (lower.includes("done") || lower.includes("complete") || lower.includes("success")) {
      return "text-accent-green";
    }
    return "text-text-secondary";
  };

  return (
    <div
      ref={containerRef}
      class="bg-bg-base border border-border rounded-md p-3 h-[140px] overflow-y-auto font-mono text-xs leading-relaxed select-text"
      style={{ "user-select": "text", "-webkit-user-select": "text" }}
    >
      <For each={logLines()}>
        {(line) => <div class={lineClass(line)}>{line}</div>}
      </For>
      {logLines().length === 0 && (
        <div class="text-text-muted italic">Waiting for action...</div>
      )}
    </div>
  );
}
