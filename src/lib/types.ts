export type Tab = "download" | "merge" | "batch";
export type Quality = "best" | "1080" | "720" | "480";
export type Format = "mp4" | "mkv" | "mp3";
export type Browser = "chrome" | "firefox" | "edge" | "brave" | "opera";

export interface DependencyStatus {
  ytdlp: boolean;
  ffmpeg: boolean;
}

export interface DownloadOptions {
  url: string;
  outputDir: string;
  quality: Quality;
  format: Format;
  useCookies: boolean;
  cookieBrowser: Browser;
}

export interface MergeOptions {
  videoPath: string;
  audioPath: string;
  outputPath: string;
  fixHeaders: boolean;
}

export interface MergeResult {
  sizeMb: number;
}

export interface CachePair {
  videoPath: string;
  audioPath: string;
  title: string;
}

export interface BatchResult {
  ok: number;
  failed: number;
}

export interface LinePayload {
  line: string;
}

export interface ProgressPayload {
  percent: number;
  eta: string;
}

export interface BatchProgress {
  current: number;
  total: number;
  title: string;
  status: "ok" | "failed";
}
