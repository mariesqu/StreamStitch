import { open } from "@tauri-apps/plugin-dialog";
import {
  downloadUrl, setDownloadUrl,
  quality, setQuality,
  format, setFormat,
  useCookies, setUseCookies,
  cookieBrowser, setCookieBrowser,
  outputFolder, setOutputFolder,
} from "../../lib/store";
import type { Quality, Format, Browser } from "../../lib/types";
import FileInput from "../shared/FileInput";
import RadioGroup from "../shared/RadioGroup";
import Checkbox from "../shared/Checkbox";
import Select from "../shared/Select";

export default function DownloadPanel() {
  const handlePaste = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text) setDownloadUrl(text);
    } catch {
      // clipboard permission denied
    }
  };

  const browseOutput = async () => {
    const selected = await open({ directory: true });
    if (selected) setOutputFolder(selected as string);
  };

  return (
    <div class="bg-bg-surface rounded-lg border border-border p-4">
      {/* URL Input */}
      <div class="mb-3">
        <label class="block text-accent-blue text-[13px] font-semibold mb-1">
          Video URL
        </label>
        <div class="flex gap-2">
          <input
            type="text"
            class="flex-1 bg-bg-base text-text-primary text-[13px] border border-border rounded px-3 py-2 outline-none focus:border-accent-blue transition-colors"
            value={downloadUrl()}
            onInput={(e) => setDownloadUrl(e.currentTarget.value)}
            placeholder="https://www.bilibili.com/video/..."
          />
          <button
            class="bg-bg-elevated text-text-secondary text-[13px] px-3 py-1 rounded cursor-pointer hover:text-text-primary transition-colors border border-transparent"
            onClick={handlePaste}
          >
            Paste
          </button>
        </div>
      </div>

      {/* Quality */}
      <RadioGroup<Quality>
        label="Quality"
        value={quality()}
        options={[
          { label: "Best", value: "best" },
          { label: "1080p", value: "1080" },
          { label: "720p", value: "720" },
          { label: "480p", value: "480" },
        ]}
        onChange={setQuality}
      />

      {/* Format */}
      <RadioGroup<Format>
        label="Format"
        value={format()}
        options={[
          { label: "MP4", value: "mp4" },
          { label: "MKV", value: "mkv" },
          { label: "Audio (MP3)", value: "mp3" },
        ]}
        onChange={setFormat}
      />

      {/* Cookies */}
      <div class="flex items-center gap-3 py-1">
        <Checkbox
          label="Use browser cookies (for VIP content)"
          checked={useCookies()}
          onChange={setUseCookies}
        />
        <Select<Browser>
          value={cookieBrowser()}
          options={[
            { label: "Chrome", value: "chrome" },
            { label: "Firefox", value: "firefox" },
            { label: "Edge", value: "edge" },
            { label: "Brave", value: "brave" },
            { label: "Opera", value: "opera" },
          ]}
          onChange={setCookieBrowser}
          disabled={!useCookies()}
        />
      </div>

      {/* Output folder */}
      <div class="mt-2">
        <FileInput
          label="Save to"
          value={outputFolder()}
          onChange={setOutputFolder}
          onBrowse={browseOutput}
          placeholder="Select output folder..."
        />
      </div>
    </div>
  );
}
