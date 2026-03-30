import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  DependencyStatus,
  DownloadOptions,
  MergeOptions,
  MergeResult,
  CachePair,
  BatchResult,
  LinePayload,
  ProgressPayload,
  BatchProgress,
} from "./types";

// Commands
export async function checkDependencies(): Promise<DependencyStatus> {
  return invoke("check_dependencies");
}

export async function startDownload(options: DownloadOptions): Promise<void> {
  return invoke("start_download", { options });
}

export async function cancelOperation(): Promise<void> {
  return invoke("cancel_operation");
}

export async function mergeFiles(options: MergeOptions): Promise<MergeResult> {
  return invoke("merge_files", { options });
}

export async function scanCache(folder: string): Promise<CachePair[]> {
  return invoke("scan_cache", { folder });
}

export async function batchMerge(
  pairs: CachePair[],
  outputFolder: string
): Promise<BatchResult> {
  return invoke("batch_merge", { pairs, outputFolder });
}

// Event listeners
export function onDownloadOutput(
  callback: (line: string) => void
): Promise<UnlistenFn> {
  return listen<LinePayload>("download-output", (event) => {
    callback(event.payload.line);
  });
}

export function onDownloadProgress(
  callback: (percent: number, eta: string) => void
): Promise<UnlistenFn> {
  return listen<ProgressPayload>("download-progress", (event) => {
    callback(event.payload.percent, event.payload.eta);
  });
}

export function onMergeOutput(
  callback: (line: string) => void
): Promise<UnlistenFn> {
  return listen<LinePayload>("merge-output", (event) => {
    callback(event.payload.line);
  });
}

export function onBatchOutput(
  callback: (line: string) => void
): Promise<UnlistenFn> {
  return listen<LinePayload>("batch-output", (event) => {
    callback(event.payload.line);
  });
}

export function onBatchProgress(
  callback: (progress: BatchProgress) => void
): Promise<UnlistenFn> {
  return listen<BatchProgress>("batch-progress", (event) => {
    callback(event.payload);
  });
}
