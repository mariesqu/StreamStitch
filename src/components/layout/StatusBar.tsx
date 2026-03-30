import { statusText } from "../../lib/store";

export default function StatusBar() {
  return (
    <div class="bg-bg-surface px-4 py-1.5 text-text-secondary text-[12px] border-t border-border">
      {statusText()}
    </div>
  );
}
