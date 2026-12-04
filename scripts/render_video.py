"""
Forma Studio — Deterministic Frame-Accurate 3D Video Renderer (HyperFrames for 3D).

Usage:
  python scripts/render_video.py <project_dir> <output.mp4> [fps=24] [--quality preview|delivery]

Example:
  python scripts/render_video.py examples/arabic-news-short examples/arabic-news-short/dist/short.mp4 24

Requires:
  - Compiled `forma-studio` release binary (`cargo build --release -p forma-studio`)
  - Chrome or Microsoft Edge installed locally
  - `pip install websocket-client imageio-ffmpeg`
"""
import argparse
import base64
import json
import math
import os
import shutil
import socket
import subprocess
import struct
import tempfile
import time
import urllib.request
from pathlib import Path

import imageio_ffmpeg
import websocket

FRAME_SIZES = {
    "9:16": ((720, 1280), (1080, 1920)),
    "16:9": ((1280, 720), (1920, 1080)),
    "1:1": ((900, 900), (1080, 1080)),
}
LOUDNESS_TARGET = "loudnorm=I=-16:LRA=11:TP=-2"


def audio_filter(ffmpeg_bin: str, path: Path, duration: float, normalize: bool) -> str:
    if not normalize:
        return "apad"

    measured = subprocess.run(
        [ffmpeg_bin, "-hide_banner", "-nostats", "-t", str(duration), "-i", str(path),
         "-vn", "-af", f"{LOUDNESS_TARGET}:print_format=json", "-f", "null", "-"],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=True,
    )
    stats, _ = json.JSONDecoder().raw_decode(measured.stderr[measured.stderr.rindex("{"):])
    fields = {
        "measured_I": "input_i", "measured_LRA": "input_lra", "measured_TP": "input_tp",
        "measured_thresh": "input_thresh", "offset": "target_offset",
    }
    if not all(math.isfinite(float(stats[field])) for field in fields.values()):
        return "apad"
    values = ":".join(f"{option}={stats[field]}" for option, field in fields.items())
    return f"atrim=end={duration},{LOUDNESS_TARGET}:{values}:linear=true,apad"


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
    parser = argparse.ArgumentParser(description="Render a Forma Studio timeline to MP4.")
    parser.add_argument("project_dir", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("fps", type=int, nargs="?", default=24)
    parser.add_argument("--quality", choices=("preview", "delivery"), default="delivery")
    parser.add_argument("--sharpen", action="store_true", help="Apply a light luma-only sharpen in FFmpeg.")
    parser.add_argument("--normalize-audio", action="store_true", help="Normalize to -16 LUFS with a -2 dBTP ceiling.")
    args = parser.parse_args()
    if args.fps < 1:
        parser.error("fps must be positive")
    repo_root = Path(__file__).resolve().parent.parent
    project_dir = args.project_dir.resolve()
    out_mp4 = args.output.resolve()
    fps = args.fps

    tl = json.loads((project_dir / "timeline.json").read_text(encoding="utf-8"))
    duration = float(tl.get("duration", 12.0))
    if not math.isfinite(duration) or duration <= 0:
        raise ValueError("Timeline duration must be finite and positive")
    total_frames = max(1, round(duration * fps))
    preview_size, delivery_size = FRAME_SIZES.get(tl.get("aspect"), FRAME_SIZES["9:16"])
    delivery = args.quality == "delivery"
    width, height = delivery_size if delivery else preview_size
    pixel_scale = width / preview_size[0]
    audio_rel = tl.get("audio")
    audio_path = (project_dir / audio_rel) if audio_rel else None

    studio_bin = find_studio_bin(repo_root)
    chrome_bin = find_browser_bin()
    ffmpeg_bin = imageio_ffmpeg.get_ffmpeg_exe()
    audio_fx = None
    if audio_path and audio_path.is_file():
        audio_fx = audio_filter(ffmpeg_bin, audio_path, total_frames / fps, args.normalize_audio)

    studio_port = free_port()
    cdp_port = free_port()
    user_data_dir = project_dir / ".forma" / "chrome_tmp"
    user_data_dir.mkdir(parents=True, exist_ok=True)

    studio_proc = subprocess.Popen(
        [str(studio_bin), "preview", str(project_dir), "--port", str(studio_port), "--no-open"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    chrome_proc = None
    temp_mp4 = None
    ws = None

    try:
        for _ in range(60):
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{studio_port}/api/state", timeout=1)
                break
            except Exception:
                time.sleep(0.1)

        studio_url = f"http://127.0.0.1:{studio_port}/?stage=shorts&autoplay=0&capture=1"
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

        ws = websocket.create_connection(ws_url, timeout=30, suppress_origin=True)
        mid = 1
        for _ in range(80):
            ready = cdp_eval(
                ws, mid,
                "typeof window.__formaSeek === 'function' && document.getElementById('partsCount')?.textContent !== '0'"
                " && (window.__formaCaptureReady?.() ?? true)",
            )
            mid += 1
            if ready:
                break
            time.sleep(0.15)
        else:
            raise RuntimeError("Forma Studio did not load the scene in the headless browser")

        out_mp4.parent.mkdir(parents=True, exist_ok=True)
        print(f"Rendering {total_frames} frames ({duration:.2f}s @ {fps} fps, {width}x{height}) -> {out_mp4}")

        ff_cmd = [
            ffmpeg_bin, "-y",
            "-f", "image2pipe", "-vcodec", "png", "-framerate", str(fps), "-i", "-",
        ]
        if audio_fx is not None:
            ff_cmd += ["-i", str(audio_path), "-map", "0:v:0", "-map", "1:a:0",
                       "-af", audio_fx, "-c:a", "aac", "-ar", "48000", "-b:a", "192k"]
        video_filters = [
            f"scale={width}:{height}:flags=lanczos:out_color_matrix=bt709:out_range=tv",
            "colorspace=iall=bt709:itrc=iec61966-2-1:all=bt709",
        ]
        if args.sharpen:
            video_filters.append("unsharp=5:5:0.25:5:5:0")
        ff_cmd += [
            "-vf", ",".join(video_filters), "-c:v", "libx264",
            "-preset", "medium" if delivery else "veryfast", "-crf", "17" if delivery else "23",
            "-pix_fmt", "yuv420p", "-color_range", "tv", "-colorspace", "bt709",
            "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart",
            "-shortest",
        ]
        with tempfile.NamedTemporaryFile(dir=out_mp4.parent, suffix=".mp4", delete=False) as pending:
            temp_mp4 = Path(pending.name)
        with tempfile.TemporaryFile() as ff_log:
            ff_proc = subprocess.Popen(ff_cmd + [str(temp_mp4)], stdin=subprocess.PIPE,
                                       stdout=subprocess.DEVNULL, stderr=ff_log)

            t0 = time.time()
            try:
                with ff_proc.stdin as frames:
                    for f in range(total_frames):
                        t_sec = f / fps
                        data_url = cdp_eval(ws, mid, f"window.__formaSeek({t_sec}, {pixel_scale})")
                        mid += 1
                        png = base64.b64decode(data_url.split(",", 1)[1])
                        if f == 0 and struct.unpack_from(">II", png, 16) != (width, height):
                            raise RuntimeError("Forma Studio returned the wrong frame size. Rebuild forma-studio.")
                        frames.write(png)
                        if f > 0 and f % (fps * 10) == 0:
                            print(f"  progress: {f}/{total_frames} ({t_sec:.1f}s) in {time.time() - t0:.1f}s")
            except BrokenPipeError:
                if ff_proc.wait() == 0:
                    raise
            except BaseException:
                if ff_proc.poll() is None:
                    ff_proc.terminate()
                ff_proc.wait()
                raise
            if ff_proc.wait() != 0:
                ff_log.seek(0)
                raise RuntimeError(f"FFmpeg failed: {ff_log.read().decode('utf-8', 'replace')[-1600:]}")

        temp_mp4.replace(out_mp4)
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
        if temp_mp4 is not None:
            temp_mp4.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
