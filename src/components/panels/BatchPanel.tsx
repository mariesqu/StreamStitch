import { open } from "@tauri-apps/plugin-dialog";
import { For } from "solid-js";
import {
  cacheFolder, setCacheFolder,
  cachePairs, setCachePairs,
  batchOutputFolder, setBatchOutputFolder,
  appendLog, clearLog, setStatusText,
} from "../../lib/store";
import { scanCache } from "../../lib/tauri";
import FileInput from "../shared/FileInput";
import Button from "../shared/Button";

export default function BatchPanel() {
  const browseCacheFolder = async () => {
    const selected = await open({ directory: true });
    if (selected) setCacheFolder(selected as string);
  };

  const browseOutputFolder = async () => {
    const selected = await open({ directory: true });
    if (selected) setBatchOutputFolder(selected as string);
  };

  const handleScan = async () => {
    const folder = cacheFolder();
    if (!folder) return;

    clearLog();
    appendLog(`Scanning: ${folder}`);

    try {
      const pairs = await scanCache(folder);
      setCachePairs(pairs);

      if (pairs.length === 0) {
        appendLog("No video+audio pairs found.");
        setStatusText("No pairs found");
      } else {
        pairs.forEach((p, i) => appendLog(`Found: ${i + 1}. ${p.title}`));
        appendLog(`\nTotal: ${pairs.length} pairs`);
        setStatusText(`Found ${pairs.length} pairs`);

        if (!batchOutputFolder()) {
          setBatchOutputFolder(`${folder}/merged_output`);
        }
      }
    } catch (err) {
      appendLog(`Error: ${err}`);
    }
  };

  return (
    <div class="bg-bg-surface rounded-lg border border-border p-4">
      <p class="text-text-secondary text-[13px] mb-3">
        Select a bilibili cache folder containing video.m4s + audio.m4s pairs
      </p>

      <FileInput
        label="Cache Folder"
        value={cacheFolder()}
        onChange={setCacheFolder}
        onBrowse={browseCacheFolder}
        extraButton={{ label: "Scan", onClick: handleScan }}
      />

      {/* Pairs list */}
      <div class="bg-bg-base border border-border rounded-md h-[100px] overflow-y-auto mb-3">
        {cachePairs().length === 0 ? (
          <div class="text-text-muted text-[12px] italic p-3">
            No pairs scanned yet
          </div>
        ) : (
          <For each={cachePairs()}>
            {(pair, i) => (
              <div class="text-text-secondary text-[13px] px-3 py-1 border-b border-border/50 last:border-b-0">
                {i() + 1}. {pair.title}
              </div>
            )}
          </For>
        )}
      </div>

      <FileInput
        label="Output Folder"
        value={batchOutputFolder()}
        onChange={setBatchOutputFolder}
        onBrowse={browseOutputFolder}
      />
    </div>
  );
}
