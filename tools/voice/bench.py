"""Run from tools/voice. Stdout contains aggregate metrics unless --details is set."""
import argparse
from collections import Counter
from math import ceil
import os
from pathlib import Path
import re
import statistics
import subprocess
import time

import psutil


def normalize(text):
    return " ".join(re.findall(r"\w+", text.casefold().replace("ё", "е")))


def cpu_seconds(process):
    times = process.cpu_times()
    return times.user + times.system


def run(args):
    rows = Path("phrases.tsv").read_text("utf8").splitlines()
    exe = "voice-probe.exe" if os.name == "nt" else "voice-probe"
    command = [Path("target/release") / exe, args.audio]
    if args.hints:
        command.append("--hints")
    if args.pad:
        command.append("--pad")
    counts, hits, blanks = Counter(), Counter(), Counter()
    latencies = []
    audio_seconds = 0
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding="utf8") as child:
        process = psutil.Process(child.pid)
        try:
            # First decode warms up kernels. Measure the same clip again below.
            child.stdin.write("0\n")
            child.stdin.flush()
            if not child.stdout.readline():
                raise RuntimeError("Warm-up failed")
            start_cpu = cpu_seconds(process)
            start = time.perf_counter()
            for i, row in enumerate(rows):
                lang, group, expected = row.split("\t")
                audio_seconds += (args.audio / f"{i:02}.pcm").stat().st_size / 32000
                child.stdin.write(f"{i}\n")
                child.stdin.flush()
                result = child.stdout.readline()
                if not result:
                    raise RuntimeError(f"Decoder stopped at {i}")
                latency, text = result.rstrip("\n").split("\t", 1)
                latencies.append(float(latency))
                key = (lang, group)
                counts[key] += 1
                hits[key] += normalize(text) == normalize(expected)
                blanks[key] += not text.strip()
                if args.details:
                    print(f"{i:02}\t{expected}\t{text}")
            elapsed = time.perf_counter() - start
            cpu = cpu_seconds(process) - start_cpu
            if os.name == "nt":
                peak = process.memory_info().peak_wset
            else:
                status = Path(f"/proc/{child.pid}/status").read_text()
                peak = int(re.search(r"VmHWM:\s+(\d+)", status)[1]) * 1024
        finally:
            child.stdin.close()
            child.wait()
    if child.returncode:
        raise RuntimeError(child.returncode)
    for key, n in counts.items():
        print(*key, f"{hits[key]}/{n} empty={blanks[key]}")
    p95 = sorted(latencies)[ceil(.95 * len(latencies)) - 1]
    print(f"median={statistics.median(latencies):.1f}ms p95={p95:.1f}ms "
          f"max={max(latencies):.1f}ms peak={peak/2**20:.1f}MiB")
    print(f"audio={audio_seconds:.2f}s wall={elapsed:.2f}s cpu={cpu:.2f}s "
          f"core={100*cpu/elapsed:.1f}%")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("audio", type=Path)
    parser.add_argument("--details", action="store_true")
    parser.add_argument("--hints", action="store_true")
    parser.add_argument("--pad", action="store_true")
    run(parser.parse_args())
