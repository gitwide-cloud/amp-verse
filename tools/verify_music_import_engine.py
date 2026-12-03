"""Finite Windows/Linux import checks with generated audio; never contacts a music service."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys


def run(args, env=None, require_tests=False):
    result = subprocess.run(args, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print(result.stdout, flush=True)
    result.check_returncode()
    if require_tests and not re.search(r"test result: ok\. [1-9][0-9]* passed", result.stdout):
        raise RuntimeError("The requested import tests did not execute")


def main():
    root = Path(__file__).resolve().parents[1]
    os.chdir(root)
    work = root / "test-output/music-import-engine"
    work.mkdir(parents=True, exist_ok=True)
    source = work / "fixture.mp3"
    run(["ffmpeg", "-n", "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i",
         "sine=frequency=440:duration=2", "-c:a", "libmp3lame", "-b:a", "256k", str(source)])
    env = dict(os.environ, AMP_LAB_LOADED_MP3=str(source))
    base = ["cargo", "test", "--locked", "-p", "amp-player", "--bin", "amp-player"]
    run(base + ["lab_editor::tests::", "--", "--test-threads=1"], env, True)
    run(base + ["lab_editor::tests::local_mp3", "--", "--ignored", "--test-threads=1"], env, True)
    run(base + ["lab_editor::tests::ffmpeg_export_smoke", "--", "--ignored", "--test-threads=1"], env, True)
    (work / "proof.json").write_text(json.dumps({
        "source_commit": os.environ.get("GITHUB_SHA", "local"), "platform": sys.platform,
        "source": "generated local sine audio",
        "passed": ["local MP3 decode and source preservation", "waveform and trim controls",
                   "unsaved edit protection", "real codec export"],
        "live_music_services_tested": False,
    }, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
