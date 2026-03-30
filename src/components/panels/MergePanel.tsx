import { open, save } from "@tauri-apps/plugin-dialog";
import {
  videoPath, setVideoPath,
  audioPath, setAudioPath,
  outputPath, setOutputPath,
  fixHeaders, setFixHeaders,
} from "../../lib/store";
import FileInput from "../shared/FileInput";
import Checkbox from "../shared/Checkbox";

export default function MergePanel() {
  const browseVideo = async () => {
    const selected = await open({
      filters: [
        { name: "Video/M4S", extensions: ["m4s", "mp4", "mkv", "webm", "avi", "flv", "mov"] },
        { name: "All Files", extensions: ["*"] },
      ],
    });
    if (selected) {
      setVideoPath(selected as string);
      if (!outputPath()) {
        const base = (selected as string).replace(/\.[^.]+$/, "");
        setOutputPath(`${base}_merged.mp4`);
      }
    }
  };

  const browseAudio = async () => {
    const selected = await open({
      filters: [
        { name: "Audio/M4S", extensions: ["m4s", "m4a", "mp3", "aac", "ogg", "wav", "opus"] },
        { name: "All Files", extensions: ["*"] },
      ],
    });
    if (selected) setAudioPath(selected as string);
  };

  const browseOutput = async () => {
    const selected = await save({
      filters: [
        { name: "MP4", extensions: ["mp4"] },
        { name: "MKV", extensions: ["mkv"] },
        { name: "All Files", extensions: ["*"] },
      ],
      defaultPath: outputPath() || undefined,
    });
    if (selected) setOutputPath(selected as string);
  };

  return (
    <div class="bg-bg-surface rounded-lg border border-border p-4">
      <FileInput
        label="Video File (.m4s, .mp4, .mkv, .webm)"
        value={videoPath()}
        onChange={setVideoPath}
        onBrowse={browseVideo}
      />

      <FileInput
        label="Audio File (.m4s, .m4a, .mp3, .aac)"
        value={audioPath()}
        onChange={setAudioPath}
        onBrowse={browseAudio}
      />

      <FileInput
        label="Output File"
        value={outputPath()}
        onChange={setOutputPath}
        onBrowse={browseOutput}
      />

      <Checkbox
        label="Auto-fix M4S headers (strip bilibili padding bytes)"
        checked={fixHeaders()}
        onChange={setFixHeaders}
      />
    </div>
  );
}
