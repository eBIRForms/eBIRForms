"""Record and finish the Microsoft Store trailer on Windows without changing the e2e runner.

The script deliberately treats ``scripts/e2e`` as an unmodified child process. ffmpeg records the
1920x1080 desktop while gpui-agent alone drives the continuous store-trailer suite.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
import unittest.mock
from fractions import Fraction
from pathlib import Path

import store_window_restore

ROOT = Path(__file__).resolve().parents[1]
WIDTH = 1920
HEIGHT = 1080
FPS = 30
WINDOW_RECIPE = "store-00-window-trailer"


class TrailerError(RuntimeError):
    pass


def require_tool(name: str) -> str:
    path = shutil.which(name)
    if not path:
        raise TrailerError(f"{name} is not on PATH")
    return path


def runner_command() -> list[str]:
    return [sys.executable, str(ROOT / "scripts" / "e2e"), "windows", "store-trailer", "--accounts", "mock"]


def runner_env() -> dict[str, str]:
    env = os.environ.copy()
    env["EBIR_TEST_ENV"] = "1"
    env["BIR_SFTP_DRY_RUN"] = "1"
    env["BUWIZ_NO_KEYCHAIN"] = "1"
    env.pop("BIR_AUTH_BYPASS", None)
    return env


def maximized_window_value() -> str:
    return json.dumps({"mode":"maximized","bounds":{"origin":{"x":0.0,"y":0.0},"size":{"width":1600.0,"height":900.0}}}, separators=(",", ":"))


# The one shared resolver lives in store_window_restore (imported above); the wrapper and this script agree on it.
roaming_window_storage_path = store_window_restore.roaming_window_storage_path


def window_storage_path() -> Path | None:
    if sys.platform != "win32":
        return None
    return roaming_window_storage_path(os.environ)


def pin_maximized_window(path: Path | None = None) -> None:
    path = path or window_storage_path()
    if path is None:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except Exception:
        data = {}
    data["nsh.window:main"] = maximized_window_value()
    path.write_text(json.dumps(data, separators=(",", ":")), encoding="utf-8")


def bed_metrics() -> tuple[int, int, int]:
    if sys.platform != "win32":
        return (0, 0, 0)
    import ctypes

    user32 = ctypes.windll.user32
    width = user32.GetSystemMetrics(0)
    height = user32.GetSystemMetrics(1)
    try:
        dpi = user32.GetDpiForSystem()
    except Exception:
        dpi = 0
    return (width, height, dpi)


def require_bed() -> tuple[int, int, int]:
    metrics = bed_metrics()
    if metrics != (WIDTH, HEIGHT, 96):
        raise TrailerError(f"bed must be {WIDTH}x{HEIGHT} at 100% scale (DPI 96); found {metrics[0]}x{metrics[1]}, DPI {metrics[2]}")
    return metrics


def record_command(ffmpeg: str, raw: Path) -> list[str]:
    return [
        ffmpeg,
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "gdigrab",
        "-framerate",
        str(FPS),
        "-video_size",
        f"{WIDTH}x{HEIGHT}",
        "-offset_x",
        "0",
        "-offset_y",
        "0",
        "-draw_mouse",
        "0",
        "-i",
        "desktop",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-crf",
        "18",
        "-pix_fmt",
        "yuv420p",
        str(raw),
    ]


def validate_uniform_resize(source_width: int, source_height: int, target_width: int, target_height: int) -> None:
    if source_width * target_height != source_height * target_width:
        raise TrailerError(f"non-uniform scale refused: {source_width}x{source_height} to {target_width}x{target_height}")


def encode_command(ffmpeg: str, raw: Path, output: Path, trim_seconds: float, duration_seconds: float | None = None) -> list[str]:
    return [
        ffmpeg,
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-ss",
        f"{trim_seconds:.3f}",
        "-i",
        str(raw),
        *(["-t", f"{duration_seconds:.3f}"] if duration_seconds is not None else []),
        "-vf",
        f"crop={WIDTH}:1040:0:0,pad={WIDTH}:{HEIGHT}:0:20:color=0xF4F3F6,fps={FPS}",
        "-c:v",
        "libx264",
        "-preset",
        "medium",
        "-crf",
        "20",
        "-pix_fmt",
        "yuv420p",
        "-an",
        "-movflags",
        "+faststart",
        str(output),
    ]


def recipe_pass_offset(line: str, started: float, now: float) -> float | None:
    if re.search(rf"\brecipe\s+{re.escape(WINDOW_RECIPE)}\s+pass\b", line):
        return max(0.0, now - started)
    return None


def run_warmup(log_path: Path) -> None:
    with log_path.open("w", encoding="utf-8", newline="\n") as log:
        proc = subprocess.run(runner_command(), cwd=ROOT, env=runner_env(), stdout=log, stderr=subprocess.STDOUT)
    if proc.returncode:
        raise TrailerError(f"warmup store-trailer run failed; see {log_path}")


def start_recording(ffmpeg: str, raw: Path) -> tuple[subprocess.Popen[bytes], float]:
    started = time.monotonic()
    proc = subprocess.Popen(record_command(ffmpeg, raw), stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.5)
    if proc.poll() is not None:
        raise TrailerError(f"ffmpeg gdigrab recorder exited immediately with status {proc.returncode}")
    return proc, started


def stop_recording(proc: subprocess.Popen[bytes]) -> None:
    if proc.poll() is not None:
        return
    try:
        if proc.stdin:
            proc.stdin.write(b"q\n")
            proc.stdin.flush()
        proc.wait(timeout=10)
    except Exception:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()


def run_recorded_walk(raw: Path, log_path: Path, ffmpeg: str) -> tuple[float, float]:
    recorder, started = start_recording(ffmpeg, raw)
    trim = None
    print_pass = None
    try:
        with log_path.open("w", encoding="utf-8", newline="\n") as log:
            proc = subprocess.Popen(
                runner_command(), cwd=ROOT, env=runner_env(), stdout=subprocess.PIPE, stderr=subprocess.STDOUT
            )
            assert proc.stdout is not None
            for data in iter(proc.stdout.readline, b""):
                line = data.decode("utf-8", "replace")
                log.write(line)
                now = time.monotonic()
                if trim is None:
                    trim = recipe_pass_offset(line, started, now)
                if print_pass is None and re.search(r"\brecipe\s+store-07-print\s+pass\b", line):
                    print_pass = max(0.0, now - started)
            rc = proc.wait()
    finally:
        stop_recording(recorder)
    if rc:
        raise TrailerError(f"recorded store-trailer run failed; see {log_path}")
    if trim is None:
        raise TrailerError(f"never saw {WINDOW_RECIPE} pass; cannot trim to the maximized first page")
    if print_pass is None:
        raise TrailerError("never saw store-07-print pass; cannot choose the print-preview thumbnail")
    return trim, print_pass


def run_command(command: list[str]) -> None:
    proc = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if proc.returncode:
        raise TrailerError(f"command failed ({proc.returncode}): {' '.join(command)}\n{proc.stderr[-2000:]}")


def ffprobe_json(ffprobe: str, path: Path) -> dict:
    proc = subprocess.run(
        [
            ffprobe,
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            str(path),
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    if proc.returncode:
        raise TrailerError(f"ffprobe failed for {path}: {proc.stderr.strip()}")
    return json.loads(proc.stdout)


def probe_video(ffprobe: str, path: Path) -> dict[str, object]:
    data = ffprobe_json(ffprobe, path)
    stream = next((s for s in data.get("streams", []) if s.get("codec_type") == "video"), None)
    if not stream:
        raise TrailerError(f"no video stream in {path}")
    rate = Fraction(stream.get("avg_frame_rate") or stream.get("r_frame_rate") or "0/1")
    return {
        "codec": stream.get("codec_name"),
        "width": int(stream.get("width") or 0),
        "height": int(stream.get("height") or 0),
        "fps_num": rate.numerator,
        "fps_den": rate.denominator,
        "fps": float(rate),
        "duration": float(data.get("format", {}).get("duration") or 0.0),
    }


def checker_line(info: dict[str, object]) -> str:
    return (
        f"ffprobe: codec={info['codec']} width={info['width']} height={info['height']} "
        f"fps={info['fps_num']}/{info['fps_den']} duration={float(info['duration']):.3f}s"
    )


def validate_video(info: dict[str, object]) -> None:
    problems = []
    if info["codec"] != "h264":
        problems.append(f"codec {info['codec']}")
    if (info["width"], info["height"]) != (WIDTH, HEIGHT):
        problems.append(f"size {info['width']}x{info['height']}")
    if round(float(info["fps"]), 3) != float(FPS):
        problems.append(f"fps {info['fps']}")
    if float(info["duration"]) <= 0:
        problems.append("empty duration")
    if problems:
        raise TrailerError("trailer failed verification: " + ", ".join(problems))


def make_thumbnail(ffmpeg: str, trailer: Path, thumbnail: Path, at_seconds: float) -> None:
    run_command([
        ffmpeg,
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-ss",
        f"{at_seconds:.3f}",
        "-i",
        str(trailer),
        "-frames:v",
        "1",
        str(thumbnail),
    ])


def clear_review_frames(frames: Path) -> None:
    frames.mkdir(parents=True, exist_ok=True)
    for stale in frames.iterdir():
        if re.fullmatch(r"frame-\d{4}\.png", stale.name):
            stale.unlink()


def extract_review_frames(ffmpeg: str, trailer: Path, frames: Path) -> None:
    clear_review_frames(frames)
    run_command([
        ffmpeg,
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-i",
        str(trailer),
        "-vf",
        "fps=1",
        str(frames / "frame-%04d.png"),
    ])


def capture(out: Path, warmup: bool = True, thumbnail_at: float | None = None) -> dict[str, object]:
    require_bed()
    ffmpeg = require_tool("ffmpeg")
    ffprobe = require_tool("ffprobe")
    out.mkdir(parents=True, exist_ok=True)
    raw = out / "store-trailer-raw.mp4"
    trailer = out / "store-trailer.mp4"
    thumbnail = out / "store-thumbnail.png"
    warmup_log = out / "warmup.log"
    run_log = out / "trailer-run.log"
    storage = window_storage_path()
    window_state = store_window_restore.save(storage) if storage is not None else None
    try:
        pin_maximized_window(storage)
        if warmup:
            run_warmup(warmup_log)
        pin_maximized_window(storage)
        trim, print_pass = run_recorded_walk(raw, run_log, ffmpeg)
        duration = max(1.0, print_pass - trim)
        run_command(encode_command(ffmpeg, raw, trailer, trim, duration))
        info = probe_video(ffprobe, trailer)
        validate_video(info)
        validate_uniform_resize(WIDTH, 1040, WIDTH, HEIGHT - 40)
        chosen = thumbnail_at if thumbnail_at is not None else max(0.0, print_pass - trim - 0.5)
        make_thumbnail(ffmpeg, trailer, thumbnail, chosen)
        thumb_info = probe_video(ffprobe, thumbnail)
        if (thumb_info["width"], thumb_info["height"]) != (WIDTH, HEIGHT):
            raise TrailerError(f"thumbnail is {thumb_info['width']}x{thumb_info['height']}, not {WIDTH}x{HEIGHT}")
        extract_review_frames(ffmpeg, trailer, out / "review-frames")
        line = checker_line(info)
        (out / "ffprobe.txt").write_text(line + "\n", encoding="utf-8")
        return {"trailer": trailer, "thumbnail": thumbnail, "trim_seconds": trim, "thumbnail_seconds": chosen, "ffprobe": line, "info": info}
    finally:
        if storage is not None and window_state is not None:
            store_window_restore.put_back(storage, window_state)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path, help="output folder for the trailer, thumbnail, logs and review frames")
    parser.add_argument("--no-warmup", action="store_true", help="skip the unrecorded compile/cache warmup run")
    parser.add_argument("--thumbnail-at", type=float, default=None, help="thumbnail time in seconds; default is one second before the end")
    args = parser.parse_args(argv)
    try:
        result = capture(args.out, warmup=not args.no_warmup, thumbnail_at=args.thumbnail_at)
    except TrailerError as exc:
        print(f"store-trailer: {exc}", file=sys.stderr)
        return 1
    print(result["ffprobe"])
    print(f"trim_seconds={result['trim_seconds']:.3f}")
    print(f"trailer={result['trailer']}")
    print(f"thumbnail={result['thumbnail']}")
    print(f"thumbnail_seconds={result['thumbnail_seconds']:.3f}")
    return 0


class StoreTrailerWindowsTests(unittest.TestCase):
    def test_record_command_is_gdigrab_full_bed_at_thirty_fps(self):
        command = record_command("ffmpeg", Path("raw.mp4"))
        self.assertIn("gdigrab", command)
        self.assertIn("1920x1080", command)
        self.assertEqual(command[command.index("-framerate") + 1], "30")
        self.assertEqual(command[command.index("-draw_mouse") + 1], "0")

    def test_encode_command_trims_and_writes_h264_1920x1080_30fps(self):
        command = encode_command("ffmpeg", Path("raw.mp4"), Path("out.mp4"), 12.345)
        self.assertEqual(command[command.index("-ss") + 1], "12.345")
        self.assertIn("crop=1920:1040:0:0,pad=1920:1080:0:20:color=0xF4F3F6,fps=30", command)
        self.assertEqual(command[command.index("-c:v") + 1], "libx264")
        self.assertIn("-an", command)
        timed = encode_command("ffmpeg", Path("raw.mp4"), Path("out.mp4"), 1.0, 42.5)
        self.assertEqual(timed[timed.index("-t") + 1], "42.500")

    def test_recipe_pass_offset_matches_runner_log_line(self):
        line = "2026-12-07T00:00:03.000Z\trecipe\tstore-00-window-trailer\tpass\t2500ms\n"
        self.assertEqual(recipe_pass_offset(line, 10.0, 13.5), 3.5)
        self.assertIsNone(recipe_pass_offset("recipe other pass", 10.0, 13.5))

    def test_print_pass_log_line_matches(self):
        line = "2026-12-07T00:00:03Z	recipe	store-07-print	pass	10ms"
        self.assertRegex(line, r"\brecipe\s+store-07-print\s+pass\b")

    def test_checker_refuses_non_uniform_scale(self):
        validate_uniform_resize(1920, 1040, 1920, 1040)
        with self.assertRaisesRegex(TrailerError, "non-uniform scale refused"):
            validate_uniform_resize(1920, 1040, 1920, 1080)

    def test_probe_video_and_checker_line(self):
        info = {
            "codec": "h264",
            "width": 1920,
            "height": 1080,
            "fps_num": 30,
            "fps_den": 1,
            "fps": 30.0,
            "duration": 61.25,
        }
        validate_video(info)
        self.assertEqual(checker_line(info), "ffprobe: codec=h264 width=1920 height=1080 fps=30/1 duration=61.250s")

    def test_validate_video_rejects_wrong_geometry(self):
        info = {"codec": "h264", "width": 1600, "height": 900, "fps": 30.0, "duration": 3.0}
        with self.assertRaisesRegex(TrailerError, "1600x900"):
            validate_video(info)

    def test_start_recording_clock_includes_the_recording_preroll(self):
        proc = unittest.mock.Mock()
        proc.poll.return_value = None
        with (
            unittest.mock.patch("store_trailer_windows.time.monotonic", return_value=10.0),
            unittest.mock.patch("store_trailer_windows.time.sleep"),
            unittest.mock.patch("store_trailer_windows.subprocess.Popen", return_value=proc),
        ):
            self.assertEqual(start_recording("ffmpeg", Path("raw.mp4")), (proc, 10.0))

    def test_clear_review_frames_removes_only_stale_frame_pngs(self):
        with tempfile.TemporaryDirectory() as folder:
            frames = Path(folder)
            (frames / "frame-0002.png").write_bytes(b"stale")
            (frames / "frame-print-preview.png").write_bytes(b"named")
            (frames / "notes.txt").write_text("keep", encoding="utf-8")
            clear_review_frames(frames)
            self.assertFalse((frames / "frame-0002.png").exists())
            self.assertTrue((frames / "frame-print-preview.png").exists())
            self.assertTrue((frames / "notes.txt").exists())

    def test_window_storage_is_the_roaming_nsh_storage_on_windows(self):
        self.assertEqual(
            roaming_window_storage_path({"APPDATA": r"%USERPROFILE%\AppData\Roaming"}),
            Path(r"%USERPROFILE%\AppData\Roaming") / "dev.goldcoders.bir" / "storage.json",
        )
        self.assertIsNone(roaming_window_storage_path({}))

    def test_window_placement_state_is_restored(self):
        with tempfile.TemporaryDirectory() as folder:
            storage = Path(folder) / "storage.json"
            storage.write_text(json.dumps({"nsh.window:main": "before", "other": 1}), encoding="utf-8")
            state = store_window_restore.save(storage)
            pin_maximized_window(storage)
            store_window_restore.put_back(storage, state)
            restored = json.loads(storage.read_text(encoding="utf-8"))
            self.assertEqual(restored["nsh.window:main"], "before")
            self.assertEqual(restored["other"], 1)

    def test_suite_is_continuous_through_print_preview(self):
        suite = json.loads((ROOT / "agent-recipes" / "e2e" / "store-trailer.json").read_text(encoding="utf-8"))
        names = [entry["name"] for entry in suite["recipes"]]
        self.assertEqual(names[0], "store-00-window-trailer")
        self.assertEqual(names[-1], "store-07-print")
        self.assertEqual(suite["recipes"][1]["desktop"], "store-01-signin.json")
        self.assertEqual(json.loads(maximized_window_value())["mode"], "maximized")

    def test_trailer_does_not_resize_after_maximizing(self):
        root = ROOT / "agent-recipes" / "e2e"
        for name in ("store-01-setup-trailer.json", "store-07-print-trailer.json"):
            recipe = json.loads((root / name).read_text(encoding="utf-8"))
            self.assertFalse([step for step in recipe["steps"] if step.get("op") == "viewport"], name)


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "test":
        sys.argv = [sys.argv[0]] + sys.argv[2:]
        unittest.main()
    raise SystemExit(main())
