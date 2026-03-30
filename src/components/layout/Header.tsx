import { ytdlpAvailable, ffmpegAvailable } from "../../lib/store";

export default function Header() {
  return (
    <div class="text-center pt-4 pb-2 px-6">
      <h1 class="text-xl font-bold text-text-primary m-0">StreamStitch</h1>
      <p class="text-text-secondary text-[13px] mt-0.5">
        Download & merge video+audio streams from 1000+ sites
      </p>
      <div class="flex items-center justify-center gap-4 mt-2">
        <StatusDot label="yt-dlp" ok={ytdlpAvailable()} />
        <StatusDot label="FFmpeg" ok={ffmpegAvailable()} />
      </div>
    </div>
  );
}

function StatusDot(props: { label: string; ok: boolean }) {
  return (
    <div class="flex items-center gap-1.5 text-[12px]">
      <div
        class={`w-2 h-2 rounded-full ${
          props.ok ? "bg-accent-green" : "bg-accent-red"
        }`}
      />
      <span class="text-text-secondary">{props.label}</span>
    </div>
  );
}
