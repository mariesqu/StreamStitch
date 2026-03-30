import { For } from "solid-js";
import { activeTab, setActiveTab } from "../../lib/store";
import type { Tab } from "../../lib/types";

const tabs: { label: string; value: Tab }[] = [
  { label: "URL Download", value: "download" },
  { label: "Manual Merge", value: "merge" },
  { label: "Batch Merge", value: "batch" },
];

export default function TabBar() {
  return (
    <div class="flex justify-center gap-1 px-6 py-2">
      <For each={tabs}>
        {(tab) => (
          <button
            class={`px-4 py-1.5 rounded-md text-[13px] font-semibold cursor-pointer transition-all duration-150 ${
              activeTab() === tab.value
                ? "bg-accent-blue/15 text-accent-blue border-b-2 border-accent-blue"
                : "bg-bg-elevated text-text-secondary hover:text-text-primary"
            }`}
            onClick={() => setActiveTab(tab.value)}
          >
            {tab.label}
          </button>
        )}
      </For>
    </div>
  );
}
