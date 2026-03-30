import { createSignal } from "solid-js";
import type { Tab, Quality, Format, Browser, CachePair } from "./types";

// Mode
export const [activeTab, setActiveTab] = createSignal<Tab>("download");

// Dependencies
export const [ytdlpAvailable, setYtdlpAvailable] = createSignal(false);
export const [ffmpegAvailable, setFfmpegAvailable] = createSignal(false);

// Processing
export const [isProcessing, setIsProcessing] = createSignal(false);
export const [statusText, setStatusText] = createSignal("Ready");
export const [progressPercent, setProgressPercent] = createSignal<number | null>(null);

// Log
export const [logLines, setLogLines] = createSignal<string[]>([]);

export function appendLog(line: string) {
  setLogLines((prev) => [...prev, line]);
}

export function clearLog() {
  setLogLines([]);
}

// Download panel
export const [downloadUrl, setDownloadUrl] = createSignal("");
export const [quality, setQuality] = createSignal<Quality>("best");
export const [format, setFormat] = createSignal<Format>("mp4");
export const [useCookies, setUseCookies] = createSignal(false);
export const [cookieBrowser, setCookieBrowser] = createSignal<Browser>("chrome");
export const [outputFolder, setOutputFolder] = createSignal("");

// Merge panel
export const [videoPath, setVideoPath] = createSignal("");
export const [audioPath, setAudioPath] = createSignal("");
export const [outputPath, setOutputPath] = createSignal("");
export const [fixHeaders, setFixHeaders] = createSignal(true);

// Batch panel
export const [cacheFolder, setCacheFolder] = createSignal("");
export const [cachePairs, setCachePairs] = createSignal<CachePair[]>([]);
export const [batchOutputFolder, setBatchOutputFolder] = createSignal("");
