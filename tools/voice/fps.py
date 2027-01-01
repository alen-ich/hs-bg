"""Compare two single-swapchain PresentMon captures of Hearthstone."""
import csv
import math
import statistics
import sys


def stats(path):
    with open(path, encoding="utf-8-sig", newline="") as stream:
        rows = csv.DictReader(stream)
        field = next((key for key in ("MsBetweenPresents", "FrameTime")
                      if key in (rows.fieldnames or [])), None)
        if not field:
            raise ValueError("Expected MsBetweenPresents or FrameTime in ms")
        frames = []
        streams = set()
        for row in rows:
            if row["Application"].lower() != "hearthstone.exe":
                continue
            streams.add((row["ProcessID"], row["SwapChainAddress"]))
            if row[field] not in ("NA", ""):
                ms = float(row[field])
                if not math.isfinite(ms) or ms < 0:
                    raise ValueError("Invalid frame interval")
                if ms:
                    frames.append(ms)
    if len(streams) != 1 or len(frames) < 100:
        raise ValueError("Select one Hearthstone process and swapchain with >=100 frames")
    return 1000 / statistics.mean(frames), sorted(frames)[math.ceil(.99 * len(frames)) - 1]


if __name__ == "__main__":
    baseline, active = map(stats, sys.argv[1:])
    for label, (fps, p99) in zip(("baseline", "active"), (baseline, active)):
        print(f"{label}: {fps:.2f} FPS, p99 {p99:.2f} ms")
    print(f"FPS loss: {100 * (1 - active[0] / baseline[0]):.2f}%")
