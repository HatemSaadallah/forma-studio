"""
Forma Studio — Deterministic Frame-Accurate 3D Video Renderer (HyperFrames for 3D).

Usage:
  python scripts/render_video.py <project_dir> <output.mp4> [fps=24]

Example:
  python scripts/render_video.py examples/arabic-news-short examples/arabic-news-short/dist/short.mp4 24

Requires:
  - Compiled `forma-studio` release binary (`cargo build --release -p forma-studio`)
  - Chrome or Microsoft Edge installed locally
  - `pip install websocket-client imageio-ffmpeg`
"""
import base64
import json
import os
import shutil
import socket
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import imageio_ffmpeg
import websocket


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def find_studio_bin(repo_root: Path) -> Path:
    ext = ".exe" if os.name == "nt" else ""
    for cand in [
        repo_root / "target" / "release" / f"forma-studio{ext}",
        repo_root / "target" / "debug" / f"forma-studio{ext}",
    ]:
        if cand.is_file():
            return cand
    found = shutil.which("forma-studio")
    if found:
        return Path(found)
    raise FileNotFoundError("forma-studio binary not found. Run: cargo build --release -p forma-studio")


def find_browser_bin() -> Path:
    candidates = [
        Path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        Path("/usr/bin/google-chrome"),
        Path("/usr/bin/chromium"),
        Path("/usr/bin/chromium-browser"),
    ]
    for c in candidates:
        if c.is_file():
            return c
    for name in ("google-chrome", "chromium", "msedge", "chrome"):
        w = shutil.which(name)
        if w:
            return Path(w)
    raise FileNotFoundError("Chrome or Edge executable not found.")


def cdp_eval(ws, msg_id: int, expr: str):
    ws.send(json.dumps({
        "id": msg_id,
        "method": "Runtime.evaluate",
        "params": {"expression": expr, "returnByValue": True, "awaitPromise": False},
    }))
    while True:
        data = json.loads(ws.recv())
        if data.get("id") == msg_id:
            if "error" in data:
                raise RuntimeError(f"CDP error: {data['error']}")
            if "exceptionDetails" in data.get("result", {}):
                raise RuntimeError(f"JS exception: {data['result']['exceptionDetails']}")
            return data.get("result", {}).get("result", {}).get("value")


def main():
    if len(sys.argv) < 3:
        print("Usage: python scripts/render_video.py <project_dir> <output.mp4> [fps=24]")
        sys.exit(2)

    repo_root = Path(__file__).resolve().parent.parent
    project_dir = Path(sys.argv[1]).resolve()
    out_mp4 = Path(sys.argv[2]).resolve()
    fps = int(sys.argv[3]) if len(sys.argv) > 3 else 24

    tl = json.loads((project_dir / "timeline.json").read_text(encoding="utf-8"))
    duration = float(tl.get("duration", 12.0))
    aspect = tl.get("aspect", "9:16")
    out_scale = "1920:1080" if aspect == "16:9" else ("1080:1080" if aspect == "1:1" else "1080:1920")
    audio_rel = tl.get("audio")
    audio_path = (project_dir / audio_rel) if audio_rel else None

    studio_bin = find_studio_bin(repo_root)
    chrome_bin = find_browser_bin()
    ffmpeg_bin = imageio_ffmpeg.get_ffmpeg_exe()

    studio_port = free_port()
    cdp_port = free_port()
    user_data_dir = project_dir / ".forma" / "chrome_tmp"
    user_data_dir.mkdir(parents=True, exist_ok=True)

    studio_proc = subprocess.Popen(
        [str(studio_bin), "preview", str(project_dir), "--port", str(studio_port), "--no-open"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    chrome_proc = None
    ff_proc = None
    ws = None

    try:
        for _ in range(60):
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{studio_port}/api/state", timeout=1)
                break
            except Exception:
                time.sleep(0.1)

        studio_url = f"http://127.0.0.1:{studio_port}/?stage=shorts&autoplay=0"
        chrome_proc = subprocess.Popen([
            str(chrome_bin),
            "--headless=new",
            "--disable-gpu-sandbox",
            "--enable-webgl",
            "--use-gl=angle",
            "--ignore-gpu-blocklist",
            "--no-first-run",
            "--no-default-browser-check",
            f"--user-data-dir={user_data_dir}",
            f"--remote-debugging-port={cdp_port}",
            "--window-size=1280,1400",
            studio_url,
        ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        ws_url = None
        for _ in range(80):
            try:
                pages = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{cdp_port}/json", timeout=1).read())
                for pg in pages:
                    if pg.get("type") == "page" and "webSocketDebuggerUrl" in pg:
                        ws_url = pg["webSocketDebuggerUrl"]
                        break
                if ws_url:
                    break
            except Exception:
                time.sleep(0.15)
        if not ws_url:
            raise RuntimeError("Failed to connect to headless browser CDP")

        ws = websocket.create_connection(ws_url, timeout=30)
        mid = 1
        for _ in range(80):
            ready = cdp_eval(
                ws, mid,
                "typeof window.__formaSeek === 'function' && document.getElementById('partsCount')?.textContent !== '0'",
            )
            mid += 1
            if ready:
                break
            time.sleep(0.15)

        total_frames = int(round(duration * fps))
        out_mp4.parent.mkdir(parents=True, exist_ok=True)
        print(f"Rendering {total_frames} frames ({duration:.2f}s @ {fps}fps, {out_scale}) -> {out_mp4}")

        ff_cmd = [
            ffmpeg_bin, "-y",
            "-f", "image2pipe", "-vcodec", "png", "-framerate", str(fps), "-i", "-",
        ]
        if audio_path and audio_path.is_file():
            ff_cmd += ["-i", str(audio_path), "-map", "0:v:0", "-map", "1:a:0", "-c:a", "aac", "-b:a", "192k"]
        ff_cmd += [
            "-vf", f"scale={out_scale}:flags=lanczos",
            "-c:v", "libx264", "-preset", "medium", "-crf", "19", "-pix_fmt", "yuv420p",
            "-movflags", "+faststart", "-shortest", str(out_mp4),
        ]
        ff_proc = subprocess.Popen(ff_cmd, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)

        t0 = time.time()
        for f in range(total_frames):
            t_sec = f / fps
            data_url = cdp_eval(ws, mid, f"window.__formaSeek({t_sec:.4f})")
            mid += 1
            png_bytes = base64.b64decode(data_url.split(",", 1)[1])
            ff_proc.stdin.write(png_bytes)
            if f > 0 and f % (fps * 10) == 0:
                print(f"  progress: {f}/{total_frames} ({t_sec:.1f}s) in {time.time() - t0:.1f}s")

        ff_proc.stdin.close()
        _, ff_err = ff_proc.communicate()
        if ff_proc.returncode != 0:
            raise RuntimeError(f"FFmpeg failed: {ff_err.decode('utf-8', 'ignore')[-800:]}")

        mb = out_mp4.stat().st_size / (1024 * 1024)
        print(f"DONE in {time.time() - t0:.1f}s -> {out_mp4} ({mb:.2f} MB)")
    finally:
        if ws:
            try: ws.close()
            except Exception: pass
        if chrome_proc:
            chrome_proc.terminate()
        if studio_proc:
            studio_proc.terminate()


if __name__ == "__main__":
    main()
