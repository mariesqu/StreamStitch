"""
Bilibili All-in-One Downloader & Merger
Paste a URL → Download → Merge → Done!

Supports: bilibili.com, bilibili.tv, and 1000+ other sites via yt-dlp

Requirements (install once):
  pip install yt-dlp
  FFmpeg installed and in PATH (download from ffmpeg.org)

Usage: python bilibili_downloader.py
"""

import tkinter as tk
from tkinter import filedialog, messagebox, ttk
import subprocess
import threading
import os
import sys
import re
import shutil
import json
import tempfile


# ─── Helpers ──────────────────────────────────────────────────────────────────

def check_tool(name):
    """Check if a command-line tool is available."""
    try:
        subprocess.run(
            [name, "--version"], capture_output=True,
            creationflags=subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
        )
        return True
    except FileNotFoundError:
        return False


def get_yt_dlp_cmd():
    """Get the yt-dlp command (could be yt-dlp or yt-dlp.exe or python -m yt_dlp)."""
    if check_tool("yt-dlp"):
        return ["yt-dlp"]
    # Try python module
    try:
        subprocess.run(
            [sys.executable, "-m", "yt_dlp", "--version"], capture_output=True,
            creationflags=subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
        )
        return [sys.executable, "-m", "yt_dlp"]
    except Exception:
        pass
    return None


# ─── M4S Header Fix (for manual/cache files) ─────────────────────────────────

def find_atom_offset(filepath):
    """Find the start of actual MP4/M4S data by locating ftyp/styp atom."""
    try:
        with open(filepath, "rb") as f:
            header = f.read(1024)
            for marker in [b'ftyp', b'styp']:
                idx = header.find(marker)
                if idx >= 4:
                    return idx - 4
                elif idx >= 0:
                    return idx
    except Exception:
        pass
    return 0


def fix_m4s_header(input_path, output_path):
    """Strip garbage bytes from bilibili M4S files."""
    offset = find_atom_offset(input_path)
    if offset <= 0:
        shutil.copy2(input_path, output_path)
        return False
    with open(input_path, "rb") as fin:
        fin.seek(offset)
        data = fin.read()
    with open(output_path, "wb") as fout:
        fout.write(data)
    return True


# ─── GUI Application ─────────────────────────────────────────────────────────

class BilibiliDownloader:
    def __init__(self, root):
        self.root = root
        self.root.title("Bilibili Downloader & Merger")
        self.root.geometry("720x680")
        self.root.resizable(False, False)
        self.root.configure(bg="#0d1117")

        # State
        self.is_processing = False
        self.current_process = None
        self.yt_dlp_cmd = get_yt_dlp_cmd()
        self.ffmpeg_available = check_tool("ffmpeg")

        self._build_ui()

    def _build_ui(self):
        # ── Title ──
        tk.Label(
            self.root, text="Bilibili Downloader & Merger",
            font=("Segoe UI", 18, "bold"), fg="#58a6ff", bg="#0d1117"
        ).pack(pady=(12, 2))

        tk.Label(
            self.root, text="Paste URL → Download → Merge → Done!   (Supports bilibili + 1000+ sites)",
            font=("Segoe UI", 9), fg="#8b949e", bg="#0d1117"
        ).pack(pady=(0, 5))

        # ── Dependency status ──
        status_frame = tk.Frame(self.root, bg="#0d1117")
        status_frame.pack(pady=(0, 5))

        yt_ok = "✅" if self.yt_dlp_cmd else "❌"
        ff_ok = "✅" if self.ffmpeg_available else "❌"

        tk.Label(
            status_frame, text=f"{yt_ok} yt-dlp    {ff_ok} FFmpeg",
            font=("Segoe UI", 9), fg="#8b949e", bg="#0d1117"
        ).pack(side="left")

        if not self.yt_dlp_cmd:
            tk.Button(
                status_frame, text="Install yt-dlp", font=("Segoe UI", 8, "bold"),
                bg="#238636", fg="white", relief="flat", padx=8, cursor="hand2",
                command=self._install_ytdlp
            ).pack(side="left", padx=(10, 0))

        # ── Mode tabs ──
        mode_frame = tk.Frame(self.root, bg="#0d1117")
        mode_frame.pack(pady=(5, 5))

        self.mode = tk.StringVar(value="url")

        for text, val in [("  URL Download  ", "url"), ("  Manual Merge  ", "manual"),
                          ("  Batch (Cache Folder)  ", "batch")]:
            tk.Radiobutton(
                mode_frame, text=text, variable=self.mode, value=val,
                font=("Segoe UI", 10, "bold"), fg="#c9d1d9", bg="#21262d",
                selectcolor="#161b22", activebackground="#21262d",
                indicatoron=False, relief="flat", padx=15, pady=5, cursor="hand2",
                command=self._switch_mode
            ).pack(side="left", padx=2)

        # ═══════════════════════════════════════════════════════
        # URL Download Panel
        # ═══════════════════════════════════════════════════════
        self.url_frame = tk.Frame(self.root, bg="#161b22",
                                   highlightbackground="#30363d", highlightthickness=1)

        # URL input
        tk.Label(
            self.url_frame, text="Video URL", font=("Segoe UI", 9, "bold"),
            fg="#58a6ff", bg="#161b22"
        ).pack(padx=15, pady=(10, 3), anchor="w")

        url_row = tk.Frame(self.url_frame, bg="#161b22")
        url_row.pack(padx=15, fill="x")

        self.url_var = tk.StringVar()
        self.url_entry = tk.Entry(
            url_row, textvariable=self.url_var, font=("Segoe UI", 10),
            bg="#0d1117", fg="#c9d1d9", insertbackground="#c9d1d9",
            relief="flat", highlightbackground="#30363d", highlightthickness=1
        )
        self.url_entry.pack(side="left", fill="x", expand=True, ipady=5)

        tk.Button(
            url_row, text="📋 Paste", font=("Segoe UI", 8),
            bg="#21262d", fg="#c9d1d9", relief="flat", padx=8, cursor="hand2",
            command=self._paste_url
        ).pack(side="left", padx=(5, 0))

        # Quality selector
        qual_frame = tk.Frame(self.url_frame, bg="#161b22")
        qual_frame.pack(padx=15, pady=(8, 3), fill="x")

        tk.Label(
            qual_frame, text="Quality:", font=("Segoe UI", 9),
            fg="#8b949e", bg="#161b22"
        ).pack(side="left")

        self.quality_var = tk.StringVar(value="best")
        for text, val in [("Best", "best"), ("1080p", "1080"), ("720p", "720"), ("480p", "480")]:
            tk.Radiobutton(
                qual_frame, text=text, variable=self.quality_var, value=val,
                font=("Segoe UI", 9), fg="#c9d1d9", bg="#161b22",
                selectcolor="#0d1117", activebackground="#161b22",
                cursor="hand2"
            ).pack(side="left", padx=(8, 0))

        # Output format
        fmt_frame = tk.Frame(self.url_frame, bg="#161b22")
        fmt_frame.pack(padx=15, pady=(3, 3), fill="x")

        tk.Label(
            fmt_frame, text="Format:", font=("Segoe UI", 9),
            fg="#8b949e", bg="#161b22"
        ).pack(side="left")

        self.format_var = tk.StringVar(value="mp4")
        for text, val in [("MP4", "mp4"), ("MKV", "mkv"), ("Audio only (MP3)", "mp3")]:
            tk.Radiobutton(
                fmt_frame, text=text, variable=self.format_var, value=val,
                font=("Segoe UI", 9), fg="#c9d1d9", bg="#161b22",
                selectcolor="#0d1117", activebackground="#161b22",
                cursor="hand2"
            ).pack(side="left", padx=(8, 0))

        # Cookies option
        cookie_frame = tk.Frame(self.url_frame, bg="#161b22")
        cookie_frame.pack(padx=15, pady=(3, 3), fill="x")

        self.use_cookies = tk.BooleanVar(value=False)
        tk.Checkbutton(
            cookie_frame, text="Use browser cookies (for 1080p+ on bilibili.com)",
            variable=self.use_cookies, font=("Segoe UI", 9),
            fg="#c9d1d9", bg="#161b22", selectcolor="#0d1117",
            activebackground="#161b22"
        ).pack(side="left")

        self.cookie_browser = tk.StringVar(value="chrome")
        self.cookie_menu = tk.OptionMenu(cookie_frame, self.cookie_browser,
                                          "chrome", "firefox", "edge", "brave", "opera")
        self.cookie_menu.config(font=("Segoe UI", 8), bg="#21262d", fg="#c9d1d9",
                                 activebackground="#30363d", highlightthickness=0)
        self.cookie_menu.pack(side="left", padx=(5, 0))

        # Output folder
        tk.Label(
            self.url_frame, text="Save to", font=("Segoe UI", 9, "bold"),
            fg="#58a6ff", bg="#161b22"
        ).pack(padx=15, pady=(8, 3), anchor="w")

        out_row = tk.Frame(self.url_frame, bg="#161b22")
        out_row.pack(padx=15, pady=(0, 10), fill="x")

        self.output_folder = tk.StringVar(
            value=os.path.join(os.path.expanduser("~"), "Downloads")
        )
        tk.Entry(
            out_row, textvariable=self.output_folder, font=("Segoe UI", 9),
            bg="#0d1117", fg="#c9d1d9", insertbackground="#c9d1d9",
            relief="flat", highlightbackground="#30363d", highlightthickness=1
        ).pack(side="left", fill="x", expand=True, ipady=4)

        tk.Button(
            out_row, text="Browse", font=("Segoe UI", 8),
            bg="#21262d", fg="#c9d1d9", relief="flat", padx=8, cursor="hand2",
            command=lambda: self._browse_folder(self.output_folder)
        ).pack(side="left", padx=(5, 0))

        # ═══════════════════════════════════════════════════════
        # Manual Merge Panel
        # ═══════════════════════════════════════════════════════
        self.manual_frame = tk.Frame(self.root, bg="#161b22",
                                      highlightbackground="#30363d", highlightthickness=1)

        self.video_path = tk.StringVar()
        self.audio_path = tk.StringVar()
        self.manual_output = tk.StringVar()

        for label, var, cmd, ftypes in [
            ("Video File (.m4s, .mp4, .mkv, .webm)", self.video_path, self._browse_video,
             [("Video/M4S", "*.m4s *.mp4 *.mkv *.webm *.avi *.flv *.mov"), ("All", "*.*")]),
            ("Audio File (.m4s, .m4a, .mp3, .aac)", self.audio_path, self._browse_audio,
             [("Audio/M4S", "*.m4s *.m4a *.mp3 *.aac *.ogg *.wav *.opus"), ("All", "*.*")]),
            ("Output File", self.manual_output, self._browse_save,
             [("MP4", "*.mp4"), ("MKV", "*.mkv"), ("All", "*.*")])
        ]:
            tk.Label(
                self.manual_frame, text=label, font=("Segoe UI", 9, "bold"),
                fg="#58a6ff", bg="#161b22"
            ).pack(padx=15, pady=(8, 2), anchor="w")

            row = tk.Frame(self.manual_frame, bg="#161b22")
            row.pack(padx=15, fill="x")

            tk.Entry(
                row, textvariable=var, font=("Segoe UI", 9),
                bg="#0d1117", fg="#c9d1d9", insertbackground="#c9d1d9",
                relief="flat", highlightbackground="#30363d", highlightthickness=1
            ).pack(side="left", fill="x", expand=True, ipady=4)

            tk.Button(
                row, text="Browse", font=("Segoe UI", 8),
                bg="#21262d", fg="#c9d1d9", relief="flat", padx=8, cursor="hand2",
                command=lambda c=cmd, f=ftypes: c(f)
            ).pack(side="left", padx=(5, 0))

        self.fix_headers_var = tk.BooleanVar(value=True)
        tk.Checkbutton(
            self.manual_frame, text="Auto-fix M4S headers (strip bilibili padding bytes)",
            variable=self.fix_headers_var, font=("Segoe UI", 9),
            fg="#c9d1d9", bg="#161b22", selectcolor="#0d1117"
        ).pack(padx=15, pady=(8, 10), anchor="w")

        # ═══════════════════════════════════════════════════════
        # Batch Panel
        # ═══════════════════════════════════════════════════════
        self.batch_frame = tk.Frame(self.root, bg="#161b22",
                                     highlightbackground="#30363d", highlightthickness=1)

        tk.Label(
            self.batch_frame, text="Select bilibili cache folder (contains video.m4s + audio.m4s)",
            font=("Segoe UI", 9), fg="#8b949e", bg="#161b22"
        ).pack(padx=15, pady=(10, 5), anchor="w")

        batch_row = tk.Frame(self.batch_frame, bg="#161b22")
        batch_row.pack(padx=15, fill="x")

        self.batch_folder = tk.StringVar()
        tk.Entry(
            batch_row, textvariable=self.batch_folder, font=("Segoe UI", 9),
            bg="#0d1117", fg="#c9d1d9", insertbackground="#c9d1d9",
            relief="flat", highlightbackground="#30363d", highlightthickness=1
        ).pack(side="left", fill="x", expand=True, ipady=4)

        tk.Button(
            batch_row, text="Browse", font=("Segoe UI", 8),
            bg="#21262d", fg="#c9d1d9", relief="flat", padx=8, cursor="hand2",
            command=lambda: self._browse_folder(self.batch_folder)
        ).pack(side="left", padx=(5, 0))

        tk.Button(
            batch_row, text="Scan", font=("Segoe UI", 8, "bold"),
            bg="#238636", fg="white", relief="flat", padx=8, cursor="hand2",
            command=self._scan_cache
        ).pack(side="left", padx=(5, 0))

        self.batch_listbox = tk.Listbox(
            self.batch_frame, font=("Segoe UI", 9), bg="#0d1117", fg="#c9d1d9",
            selectbackground="#1f6feb", relief="flat", height=4,
            highlightbackground="#30363d", highlightthickness=1
        )
        self.batch_listbox.pack(padx=15, pady=(5, 5), fill="both", expand=True)

        batch_out_row = tk.Frame(self.batch_frame, bg="#161b22")
        batch_out_row.pack(padx=15, pady=(0, 10), fill="x")

        tk.Label(batch_out_row, text="Output:", font=("Segoe UI", 9),
                 fg="#8b949e", bg="#161b22").pack(side="left")

        self.batch_output = tk.StringVar()
        tk.Entry(
            batch_out_row, textvariable=self.batch_output, font=("Segoe UI", 9),
            bg="#0d1117", fg="#c9d1d9", insertbackground="#c9d1d9",
            relief="flat", highlightbackground="#30363d", highlightthickness=1
        ).pack(side="left", fill="x", expand=True, padx=5, ipady=4)

        tk.Button(
            batch_out_row, text="Browse", font=("Segoe UI", 8),
            bg="#21262d", fg="#c9d1d9", relief="flat", padx=8, cursor="hand2",
            command=lambda: self._browse_folder(self.batch_output)
        ).pack(side="left")

        # ═══════════════════════════════════════════════════════
        # Progress + Buttons + Log (shared)
        # ═══════════════════════════════════════════════════════
        style = ttk.Style()
        style.theme_use('default')
        style.configure("bili.Horizontal.TProgressbar",
                         troughcolor="#161b22", background="#58a6ff",
                         darkcolor="#58a6ff", lightcolor="#58a6ff", bordercolor="#30363d")

        self.progress = ttk.Progressbar(
            self.root, style="bili.Horizontal.TProgressbar",
            orient="horizontal", length=670, mode="indeterminate"
        )
        self.progress.pack(padx=25, pady=(8, 5))

        # Buttons
        btn_frame = tk.Frame(self.root, bg="#0d1117")
        btn_frame.pack(pady=(3, 5))

        self.action_btn = tk.Button(
            btn_frame, text="⬇  Download & Merge", font=("Segoe UI", 12, "bold"),
            bg="#238636", fg="white", activebackground="#2ea043",
            relief="flat", padx=25, pady=6, cursor="hand2",
            command=self._start_action
        )
        self.action_btn.pack(side="left", padx=5)

        self.cancel_btn = tk.Button(
            btn_frame, text="✕ Cancel", font=("Segoe UI", 10),
            bg="#da3633", fg="white", activebackground="#f85149",
            relief="flat", padx=15, pady=6, cursor="hand2",
            command=self._cancel, state="disabled"
        )
        self.cancel_btn.pack(side="left", padx=5)

        # Log
        log_frame = tk.Frame(self.root, bg="#0d1117")
        log_frame.pack(padx=25, pady=(5, 5), fill="both", expand=True)

        self.log_text = tk.Text(
            log_frame, font=("Consolas", 8), bg="#0d1117", fg="#8b949e",
            relief="flat", height=6, highlightbackground="#30363d",
            highlightthickness=1, wrap="word"
        )
        scrollbar = tk.Scrollbar(log_frame, command=self.log_text.yview)
        self.log_text.configure(yscrollcommand=scrollbar.set)
        scrollbar.pack(side="right", fill="y")
        self.log_text.pack(side="left", fill="both", expand=True)

        # Status bar
        self.status_var = tk.StringVar(value="Ready")
        tk.Label(
            self.root, textvariable=self.status_var,
            font=("Segoe UI", 9), fg="#8b949e", bg="#161b22",
            anchor="w", padx=10, pady=4
        ).pack(fill="x", side="bottom")

        # Show URL mode by default
        self._switch_mode()

    # ── Mode switching ──

    def _switch_mode(self):
        for frame in [self.url_frame, self.manual_frame, self.batch_frame]:
            frame.pack_forget()

        mode = self.mode.get()
        target = {"url": self.url_frame, "manual": self.manual_frame, "batch": self.batch_frame}[mode]
        target.pack(padx=25, pady=5, fill="both", after=self.mode.get() and self.root.winfo_children()[3])

        btn_text = {
            "url": "⬇  Download & Merge",
            "manual": "🔗  Merge Files",
            "batch": "🔗  Batch Merge"
        }[mode]
        self.action_btn.configure(text=btn_text)

    # ── Logging ──

    def _log(self, msg):
        self.log_text.insert("end", msg + "\n")
        self.log_text.see("end")
        self.root.update_idletasks()

    def _clear_log(self):
        self.log_text.delete("1.0", "end")

    # ── Browse helpers ──

    def _browse_folder(self, var):
        path = filedialog.askdirectory()
        if path:
            var.set(path)

    def _paste_url(self):
        try:
            self.url_var.set(self.root.clipboard_get())
        except Exception:
            pass

    def _browse_video(self, ftypes):
        path = filedialog.askopenfilename(title="Select Video", filetypes=ftypes)
        if path:
            self.video_path.set(path)
            if not self.manual_output.get():
                base = os.path.splitext(path)[0]
                self.manual_output.set(f"{base}_merged.mp4")

    def _browse_audio(self, ftypes):
        path = filedialog.askopenfilename(title="Select Audio", filetypes=ftypes)
        if path:
            self.audio_path.set(path)

    def _browse_save(self, ftypes):
        path = filedialog.asksaveasfilename(title="Save As", filetypes=ftypes, defaultextension=".mp4")
        if path:
            self.manual_output.set(path)

    # ── Install yt-dlp ──

    def _install_ytdlp(self):
        self._clear_log()
        self._log("Installing yt-dlp via pip...")
        self.action_btn.configure(state="disabled")

        def do_install():
            try:
                result = subprocess.run(
                    [sys.executable, "-m", "pip", "install", "-U", "yt-dlp"],
                    capture_output=True, text=True,
                    creationflags=subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
                )
                self.root.after(0, self._log, result.stdout[-500:] if result.stdout else "")
                if result.returncode == 0:
                    self.yt_dlp_cmd = get_yt_dlp_cmd()
                    self.root.after(0, self._log, "yt-dlp installed successfully! Restart the app.")
                    self.root.after(0, lambda: messagebox.showinfo("Done", "yt-dlp installed! Restart the app."))
                else:
                    self.root.after(0, self._log, f"Error: {result.stderr[-300:]}")
            except Exception as e:
                self.root.after(0, self._log, f"Error: {e}")
            finally:
                self.root.after(0, lambda: self.action_btn.configure(state="normal"))

        threading.Thread(target=do_install, daemon=True).start()

    # ── Actions ──

    def _start_action(self):
        if self.is_processing:
            return

        mode = self.mode.get()
        if mode == "url":
            self._start_url_download()
        elif mode == "manual":
            self._start_manual_merge()
        elif mode == "batch":
            self._start_batch_merge()

    def _set_processing(self, active):
        self.is_processing = active
        self.action_btn.configure(state="disabled" if active else "normal")
        self.cancel_btn.configure(state="normal" if active else "disabled")
        if active:
            self.progress.start(15)
        else:
            self.progress.stop()

    def _cancel(self):
        if self.current_process:
            try:
                self.current_process.terminate()
            except Exception:
                pass
        self._set_processing(False)
        self.status_var.set("Cancelled")
        self._log("Operation cancelled by user.")

    # ── URL Download ──

    def _start_url_download(self):
        url = self.url_var.get().strip()
        if not url:
            messagebox.showwarning("No URL", "Please paste a video URL.")
            return

        if not self.yt_dlp_cmd:
            messagebox.showerror("yt-dlp Not Found",
                                 "yt-dlp is required for URL downloads.\n\n"
                                 "Install with: pip install yt-dlp")
            return

        output_dir = self.output_folder.get().strip()
        os.makedirs(output_dir, exist_ok=True)

        self._clear_log()
        self._set_processing(True)
        self.status_var.set("Downloading...")

        thread = threading.Thread(target=self._do_url_download,
                                   args=(url, output_dir), daemon=True)
        thread.start()

    def _do_url_download(self, url, output_dir):
        try:
            # Build yt-dlp command
            cmd = list(self.yt_dlp_cmd)

            # Output template
            output_template = os.path.join(output_dir, "%(title)s.%(ext)s")
            cmd.extend(["-o", output_template])

            # Quality selection
            quality = self.quality_var.get()
            fmt = self.format_var.get()

            if fmt == "mp3":
                cmd.extend(["-x", "--audio-format", "mp3"])
            else:
                if quality == "best":
                    cmd.extend(["-f", "bv*+ba/b"])
                else:
                    cmd.extend(["-f", f"bv*[height<={quality}]+ba/b[height<={quality}]"])

                cmd.extend(["--merge-output-format", fmt])

            # Cookies
            if self.use_cookies.get():
                cmd.extend(["--cookies-from-browser", self.cookie_browser.get()])

            # General options
            cmd.extend([
                "--no-playlist",        # Single video only
                "--progress",           # Show progress
                "--newline",            # Progress on new lines (easier to parse)
                "--no-warnings",        # Cleaner output
                "--encoding", "utf-8",
            ])

            # Add URL
            cmd.append(url)

            self.root.after(0, self._log, f"Command: {' '.join(cmd[:5])}...")
            self.root.after(0, self._log, f"Downloading from: {url}\n")

            # Run with real-time output
            creation_flags = subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
            self.current_process = subprocess.Popen(
                cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                text=True, encoding="utf-8", errors="replace",
                creationflags=creation_flags
            )

            for line in self.current_process.stdout:
                line = line.strip()
                if line:
                    # Update status with download progress
                    if "%" in line and "ETA" in line:
                        self.root.after(0, lambda l=line: self.status_var.set(l[:80]))
                    self.root.after(0, self._log, line)

            self.current_process.wait()
            return_code = self.current_process.returncode
            self.current_process = None

            if return_code == 0:
                self.root.after(0, self._log, "\n✅ Download complete!")
                self.root.after(0, lambda: self.status_var.set("Download complete!"))
                self.root.after(0, lambda: messagebox.showinfo(
                    "Success!", f"Video downloaded and merged!\n\nSaved to: {output_dir}"))
            else:
                self.root.after(0, self._log, f"\n❌ Download failed (exit code {return_code})")
                self.root.after(0, lambda: self.status_var.set("Download failed"))

        except Exception as e:
            self.root.after(0, self._log, f"Error: {e}")
            self.root.after(0, lambda: self.status_var.set("Error"))
        finally:
            self.root.after(0, lambda: self._set_processing(False))

    # ── Manual Merge ──

    def _start_manual_merge(self):
        video = self.video_path.get().strip()
        audio = self.audio_path.get().strip()
        output = self.manual_output.get().strip()

        if not all([video, audio, output]):
            messagebox.showwarning("Missing Files", "Please select video, audio, and output files.")
            return

        if not self.ffmpeg_available:
            messagebox.showerror("FFmpeg Not Found", "FFmpeg is required.\nDownload from ffmpeg.org")
            return

        self._clear_log()
        self._set_processing(True)
        self.status_var.set("Merging...")

        thread = threading.Thread(target=self._do_manual_merge,
                                   args=(video, audio, output), daemon=True)
        thread.start()

    def _do_manual_merge(self, video, audio, output):
        temp_files = []
        try:
            actual_video = video
            actual_audio = audio

            # Fix M4S headers if enabled
            if self.fix_headers_var.get():
                if find_atom_offset(video) > 0:
                    self.root.after(0, self._log, "Fixing video M4S header...")
                    tmp = tempfile.mktemp(suffix=".m4s")
                    fix_m4s_header(video, tmp)
                    actual_video = tmp
                    temp_files.append(tmp)

                if find_atom_offset(audio) > 0:
                    self.root.after(0, self._log, "Fixing audio M4S header...")
                    tmp = tempfile.mktemp(suffix=".m4s")
                    fix_m4s_header(audio, tmp)
                    actual_audio = tmp
                    temp_files.append(tmp)

            cmd = ["ffmpeg", "-i", actual_video, "-i", actual_audio,
                   "-c:v", "copy", "-c:a", "copy", "-shortest", "-y", output]

            self.root.after(0, self._log, f"Running FFmpeg merge...")

            result = subprocess.run(
                cmd, capture_output=True, text=True,
                creationflags=subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
            )

            if result.returncode == 0:
                size_mb = os.path.getsize(output) / (1024 * 1024)
                self.root.after(0, self._log, f"\n✅ Merged! ({size_mb:.1f} MB)")
                self.root.after(0, lambda: self.status_var.set(f"Done! {size_mb:.1f} MB"))
                self.root.after(0, lambda: messagebox.showinfo("Success!", f"Merged: {size_mb:.1f} MB"))
            else:
                self.root.after(0, self._log, f"Error: {result.stderr[-300:]}")
                self.root.after(0, lambda: self.status_var.set("Merge failed"))

        except Exception as e:
            self.root.after(0, self._log, f"Error: {e}")
        finally:
            for tmp in temp_files:
                try:
                    os.remove(tmp)
                except Exception:
                    pass
            self.root.after(0, lambda: self._set_processing(False))

    # ── Batch Cache Merge ──

    def _scan_cache(self):
        folder = self.batch_folder.get().strip()
        if not folder or not os.path.isdir(folder):
            messagebox.showwarning("Invalid", "Please select a valid folder.")
            return

        self._clear_log()
        self._log(f"Scanning: {folder}")
        self.batch_pairs = []
        self.batch_listbox.delete(0, "end")

        for root_dir, dirs, files in os.walk(folder):
            files_lower = {f.lower(): f for f in files}
            if "video.m4s" in files_lower and "audio.m4s" in files_lower:
                video = os.path.join(root_dir, files_lower["video.m4s"])
                audio = os.path.join(root_dir, files_lower["audio.m4s"])

                # Try to find title
                title = None
                for jf in ["index.json", "entry.json"]:
                    for check_dir in [root_dir, os.path.dirname(root_dir)]:
                        jp = os.path.join(check_dir, jf)
                        if os.path.exists(jp):
                            try:
                                with open(jp, "r", encoding="utf-8") as f:
                                    data = json.load(f)
                                for key in ["title", "name", "videoTitle"]:
                                    if key in data and isinstance(data[key], str):
                                        title = data[key]
                                        break
                            except Exception:
                                pass
                        if title:
                            break
                    if title:
                        break

                title = title or os.path.basename(root_dir)
                self.batch_pairs.append({"video": video, "audio": audio, "title": title})
                self.batch_listbox.insert("end", f"  {len(self.batch_pairs)}. {title}")
                self._log(f"Found: {title}")

        if not self.batch_pairs:
            self._log("No video+audio pairs found.")
            messagebox.showinfo("Nothing Found", "No video.m4s + audio.m4s pairs found.")
        else:
            self._log(f"\nTotal: {len(self.batch_pairs)} pairs")
            self.status_var.set(f"Found {len(self.batch_pairs)} pairs")

        if not self.batch_output.get():
            self.batch_output.set(os.path.join(folder, "merged_output"))

    def _start_batch_merge(self):
        if not hasattr(self, 'batch_pairs') or not self.batch_pairs:
            messagebox.showwarning("No Pairs", "Scan a folder first.")
            return

        out_folder = self.batch_output.get().strip()
        if not out_folder:
            messagebox.showwarning("No Output", "Select an output folder.")
            return

        os.makedirs(out_folder, exist_ok=True)
        self._clear_log()
        self._set_processing(True)

        thread = threading.Thread(target=self._do_batch_merge,
                                   args=(self.batch_pairs, out_folder), daemon=True)
        thread.start()

    def _do_batch_merge(self, pairs, out_folder):
        ok, fail = 0, 0

        for i, pair in enumerate(pairs):
            safe_name = "".join(c if c.isalnum() or c in " -_." else "_" for c in pair["title"])
            output = os.path.join(out_folder, f"{safe_name}.mp4")
            self.root.after(0, self._log, f"\n[{i + 1}/{len(pairs)}] {pair['title']}")

            temp_files = []
            try:
                v, a = pair["video"], pair["audio"]

                if find_atom_offset(v) > 0:
                    tmp = tempfile.mktemp(suffix=".m4s")
                    fix_m4s_header(v, tmp)
                    v = tmp
                    temp_files.append(tmp)

                if find_atom_offset(a) > 0:
                    tmp = tempfile.mktemp(suffix=".m4s")
                    fix_m4s_header(a, tmp)
                    a = tmp
                    temp_files.append(tmp)

                result = subprocess.run(
                    ["ffmpeg", "-i", v, "-i", a, "-c:v", "copy", "-c:a", "copy",
                     "-shortest", "-y", output],
                    capture_output=True, text=True,
                    creationflags=subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
                )

                if result.returncode == 0:
                    size_mb = os.path.getsize(output) / (1024 * 1024)
                    self.root.after(0, self._log, f"  ✅ Done ({size_mb:.1f} MB)")
                    ok += 1
                else:
                    self.root.after(0, self._log, f"  ❌ Failed")
                    fail += 1
            except Exception as e:
                self.root.after(0, self._log, f"  ❌ Error: {e}")
                fail += 1
            finally:
                for tmp in temp_files:
                    try:
                        os.remove(tmp)
                    except Exception:
                        pass

        self.root.after(0, self._log, f"\n{'='*40}\nDone: {ok} OK, {fail} failed")
        self.root.after(0, lambda: self.status_var.set(f"Batch done: {ok} OK, {fail} failed"))
        self.root.after(0, lambda: self._set_processing(False))
        self.root.after(0, lambda: messagebox.showinfo(
            "Batch Complete", f"Merged: {ok}\nFailed: {fail}\n\nOutput: {out_folder}"))


# ─── Entry Point ──────────────────────────────────────────────────────────────

def main():
    root = tk.Tk()
    root.update_idletasks()
    x = (root.winfo_screenwidth() // 2) - (720 // 2)
    y = (root.winfo_screenheight() // 2) - (680 // 2)
    root.geometry(f"720x680+{x}+{y}")

    app = BilibiliDownloader(root)
    root.mainloop()


if __name__ == "__main__":
    main()
