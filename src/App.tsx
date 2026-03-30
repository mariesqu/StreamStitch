import { onMount, onCleanup, Show } from "solid-js";
import "./app.css";

import Header from "./components/layout/Header";
import TabBar from "./components/layout/TabBar";
import StatusBar from "./components/layout/StatusBar";
import ActionBar from "./components/layout/ActionBar";
import DownloadPanel from "./components/panels/DownloadPanel";
import MergePanel from "./components/panels/MergePanel";
import BatchPanel from "./components/panels/BatchPanel";
import ProgressBar from "./components/shared/ProgressBar";
import LogOutput from "./components/shared/LogOutput";

import {
  activeTab,
  isProcessing, setIsProcessing,
  setStatusText,
  progressPercent, setProgressPercent,
  appendLog, clearLog,
  setYtdlpAvailable, setFfmpegAvailable,
  downloadUrl, quality, format, useCookies, cookieBrowser, outputFolder,
  videoPath, audioPath, outputPath, fixHeaders,
  cachePairs, batchOutputFolder,
} from "./lib/store";

import {
  checkDependencies,
  startDownload,
  cancelOperation,
  mergeFiles,
  batchMerge,
  onDownloadOutput,
  onDownloadProgress,
  onMergeOutput,
  onBatchOutput,
  onBatchProgress,
} from "./lib/tauri";

import type { UnlistenFn } from "@tauri-apps/api/event";

export default function App() {
  const unlisteners: UnlistenFn[] = [];

  onMount(async () => {
    try {
      const status = await checkDependencies();
      setYtdlpAvailable(status.ytdlp);
      setFfmpegAvailable(status.ffmpeg);
    } catch {
      // Will show as unavailable
    }

    unlisteners.push(await onDownloadOutput((line) => appendLog(line)));
    unlisteners.push(
      await onDownloadProgress((percent, eta) => {
        setProgressPercent(percent);
        setStatusText(`Downloading... ${percent.toFixed(1)}% ${eta ? `ETA ${eta}` : ""}`);
      })
    );
    unlisteners.push(await onMergeOutput((line) => appendLog(line)));
    unlisteners.push(await onBatchOutput((line) => appendLog(line)));
    unlisteners.push(
      await onBatchProgress((progress) => {
        setProgressPercent((progress.current / progress.total) * 100);
        setStatusText(`Batch: ${progress.current}/${progress.total} - ${progress.title}`);
      })
    );
  });

  onCleanup(() => {
    unlisteners.forEach((fn) => fn());
  });

  const handleAction = async () => {
    if (isProcessing()) return;

    const tab = activeTab();
    clearLog();
    setIsProcessing(true);
    setProgressPercent(null);

    try {
      if (tab === "download") {
        const url = downloadUrl().trim();
        if (!url) {
          appendLog("Error: Please paste a video URL.");
          return;
        }
        setStatusText("Downloading...");
        await startDownload({
          url,
          outputDir: outputFolder(),
          quality: quality(),
          format: format(),
          useCookies: useCookies(),
          cookieBrowser: cookieBrowser(),
        });
        appendLog("\nDownload complete!");
        setStatusText("Download complete!");
      } else if (tab === "merge") {
        const v = videoPath().trim();
        const a = audioPath().trim();
        const o = outputPath().trim();
        if (!v || !a || !o) {
          appendLog("Error: Please select video, audio, and output files.");
          return;
        }
        setStatusText("Merging...");
        const result = await mergeFiles({
          videoPath: v,
          audioPath: a,
          outputPath: o,
          fixHeaders: fixHeaders(),
        });
        appendLog(`\nMerged! (${result.sizeMb.toFixed(1)} MB)`);
        setStatusText(`Done! ${result.sizeMb.toFixed(1)} MB`);
      } else if (tab === "batch") {
        const pairs = cachePairs();
        const outFolder = batchOutputFolder().trim();
        if (pairs.length === 0) {
          appendLog("Error: Scan a folder first.");
          return;
        }
        if (!outFolder) {
          appendLog("Error: Select an output folder.");
          return;
        }
        setStatusText("Batch merging...");
        const result = await batchMerge(pairs, outFolder);
        appendLog(`\nDone: ${result.ok} OK, ${result.failed} failed`);
        setStatusText(`Batch done: ${result.ok} OK, ${result.failed} failed`);
      }
    } catch (err) {
      const msg = String(err);
      if (!msg.includes("cancelled")) {
        appendLog(`Error: ${msg}`);
        setStatusText("Error");
      }
    } finally {
      setIsProcessing(false);
      setProgressPercent(null);
    }
  };

  const handleCancel = async () => {
    try {
      await cancelOperation();
      appendLog("Operation cancelled by user.");
      setStatusText("Cancelled");
    } catch {
      // ignore
    }
  };

  return (
    <div class="flex flex-col h-screen">
      <Header />
      <TabBar />

      <div class="flex-1 overflow-y-auto px-6 py-1">
        <Show when={activeTab() === "download"}>
          <DownloadPanel />
        </Show>
        <Show when={activeTab() === "merge"}>
          <MergePanel />
        </Show>
        <Show when={activeTab() === "batch"}>
          <BatchPanel />
        </Show>
      </div>

      <div class="px-6">
        <ProgressBar percent={progressPercent()} show={isProcessing()} />
      </div>

      <ActionBar onAction={handleAction} onCancel={handleCancel} />

      <div class="px-6 pb-1">
        <LogOutput />
      </div>

      <StatusBar />
    </div>
  );
}
