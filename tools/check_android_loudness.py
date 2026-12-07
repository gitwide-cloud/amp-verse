#!/usr/bin/env python3
"""Compare the actual Android source meter with FFmpeg on generated PCM only.
No Android device, audio output, downloads, music-library access or preparation writes.
"""
import argparse
import array
import hashlib
import json
import math
import os
from pathlib import Path
import random
import re
import shutil
import subprocess
import sys

HELPER = """package cloud.gitwide.ampverse;
import java.io.*;
import java.util.*;
public class MeterFixture {
 public static void main(String[] args)throws Exception {
  int channels=Integer.parseInt(args[1]);PcmLoudness meter=new PcmLoudness(48000,channels);
  try(DataInputStream input=new DataInputStream(new BufferedInputStream(new FileInputStream(args[0])))) {
   while(input.available()>0){float left=Float.intBitsToFloat(Integer.reverseBytes(input.readInt()));float right=channels==2?Float.intBitsToFloat(Integer.reverseBytes(input.readInt())):0;meter.accept(left,right);}
  }
  OptionalDouble value=meter.integrated();System.out.println(value.isPresent()?String.format(Locale.ROOT,"%.9f",value.getAsDouble()):"unmeasurable");
 }
}
"""


def fixture(name, channels, seconds):
    rng = random.Random(762)
    pcm = array.array("f")
    for frame in range(48000 * seconds):
        t = frame / 48000
        if name == "silence":
            left = right = 0
        elif name == "stereo-noise":
            left, right = .1 * rng.gauss(0, 1), .1 * rng.gauss(0, 1)
        elif name == "quiet-intro":
            level = .001 if t < 4 else .3
            left = right = level * (math.sin(2 * math.pi * 220 * t) + .25 * math.sin(2 * math.pi * 4000 * t))
        elif name == "dynamic":
            left = right = .05 * math.sin(2 * math.pi * 440 * t) + (.8 if frame % 24000 == 0 else 0)
        else:
            left = right = (.25 if name == "mono-tone" else .8) * math.sin(2 * math.pi * 1000 * t)
        pcm.append(left)
        if channels == 2:
            pcm.append(right)
    if sys.byteorder != "little":
        pcm.byteswap()
    return pcm.tobytes()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--java-home", type=Path, default=os.environ.get("JAVA_HOME"))
    parser.add_argument("--ffmpeg", default="ffmpeg")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.java_home is None:
        parser.error("Provide --java-home or JAVA_HOME")
    suffix = ".exe" if os.name == "nt" else ""
    java = args.java_home / "bin" / ("java" + suffix)
    javac = args.java_home / "bin" / ("javac" + suffix)
    ffmpeg = shutil.which(args.ffmpeg)
    if not java.is_file() or not javac.is_file() or not ffmpeg:
        parser.error("The specified JDK and FFmpeg are required; no software is installed by this check")
    args.out.mkdir(parents=True, exist_ok=True)
    report_path = args.out / "report.json"
    report_path.write_text(json.dumps({"status": "running", "passed": False}) + "\n", encoding="utf8")
    classes = args.out / "classes"
    classes.mkdir(exist_ok=True)
    helper = args.out / "MeterFixture.java"
    helper.write_text(HELPER, encoding="utf8")
    root = Path(__file__).resolve().parents[1]
    source = root / "android/app/src/main/java/cloud/gitwide/ampverse/PcmLoudness.java"
    compile_result = subprocess.run([str(javac), "-J-Xmx128m", "--release", "8", "-encoding", "UTF-8", "-d", str(classes), str(source), str(helper)], capture_output=True, text=True, timeout=60)
    (args.out / "compile.log").write_text(compile_result.stdout + compile_result.stderr, encoding="utf8")
    compile_result.check_returncode()
    results = []
    for name, channels, seconds in [("mono-tone", 1, 6), ("stereo-loud", 2, 6), ("stereo-noise", 2, 6), ("quiet-intro", 2, 8), ("dynamic", 2, 6), ("silence", 2, 3)]:
        pcm = fixture(name, channels, seconds)
        audio = args.out / (name + ".f32")
        audio.write_bytes(pcm)
        measured = subprocess.run([ffmpeg, "-hide_banner", "-nostdin", "-nostats", "-threads", "1", "-f", "f32le", "-ar", "48000", "-ac", str(channels), "-i", str(audio), "-af", "ebur128=framelog=verbose", "-f", "null", "-"], capture_output=True, text=True, timeout=30)
        (args.out / (name + "-ffmpeg.log")).write_text(measured.stderr, encoding="utf8")
        measured.check_returncode()
        reference = float(re.findall(r"I:\s*([-+0-9.]+)\s*LUFS", measured.stderr)[-1])
        output = subprocess.run([str(java), "-Xmx128m", "-cp", str(classes), "cloud.gitwide.ampverse.MeterFixture", str(audio), str(channels)], capture_output=True, text=True, timeout=15, check=True).stdout.strip()
        value = None if output == "unmeasurable" else float(output)
        passed = value is None and reference <= -69.9 if name == "silence" else value is not None and abs(value - reference) <= .15
        results.append({"case": name, "channels": channels, "pcm_sha256": hashlib.sha256(pcm).hexdigest(), "java_lufs": value, "ffmpeg_lufs": reference, "passed": passed})
        print(name, value, reference, "PASS" if passed else "FAIL")
    receipt = {"status": "passed" if all(row["passed"] for row in results) else "failed", "passed": all(row["passed"] for row in results), "scope": "Generated PCM source loudness only; no handset or true-peak acceptance", "tolerance_lu": .15, "source_sha256": hashlib.sha256(source.read_bytes()).hexdigest(), "cases": results}
    report_path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf8")
    return 0 if all(row["passed"] for row in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
