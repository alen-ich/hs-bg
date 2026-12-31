"""Check draw calibration on disjoint analysis.jsonl or recorded.jsonl files."""
import argparse
from collections import defaultdict
import json
from math import sqrt
from pathlib import Path


def load(paths):
    seen = set()
    for path in paths:
        with path.open(encoding="utf8") as source:
            for line in source:
                row = json.loads(line)
                key = row["match_id"], row["turn"]
                if key in seen:
                    raise ValueError(f"Duplicate combat {key}")
                seen.add(key)
                if row.get("actual") is None or row.get("skip"):
                    continue
                counts = row["outcomes"]
                if len(counts) != 3 or sum(counts) != 10000 or row["actual"] not in range(3):
                    raise ValueError(f"Unexpected forecast {key}")
                yield row


def summary(rows, nonloss=False):
    # Each match is a cluster. Center its residual by its own fight count
    # times the overall gap, so long and short games get the right weight.
    matches = defaultdict(list)
    observed = expected = squared = 0
    for row in rows:
        if nonloss and row["actual"] == 1:
            continue
        win, loss, draw = row["outcomes"]
        total = win + draw if nonloss else win + draw + loss
        if not total:
            raise ValueError("Undefined conditional probability")
        probability = draw / total
        outcome = int(row["actual"] == 2)
        matches[row["match_id"]].append(outcome - probability)
        observed += outcome
        expected += probability
        squared += (outcome - probability) ** 2
    n = sum(map(len, matches.values()))
    m = len(matches)
    if not n:
        return None
    gap = (observed - expected) / n
    variance = sum((sum(group) - gap * len(group)) ** 2 for group in matches.values())
    margin = 1.96 * sqrt(variance * m / (m - 1)) / n if m > 1 else None
    return n, m, observed, expected, gap, margin, squared / n


def report(label, rows, nonloss=False):
    result = summary(rows, nonloss)
    if not result:
        return
    n, m, actual, expected, gap, margin, brier = result
    ci = "n/a" if margin is None else f"[{100*(gap-margin):.2f}, {100*(gap+margin):.2f}]"
    print(f"{label:16} {n:6} {m:5} {actual:6} {expected:9.2f} {gap*100:+6.2f} {ci:18} {brier:.6f}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    rows = list(load(parser.parse_args().files))
    print("Sample           fights games  draws  expected gap_pp  approx_95%_pp     Brier")
    report("All", rows)
    report("Given no loss", rows, nonloss=True)
    report("Enemy Forager", (r for r in rows if any(
        (card or "").startswith("BG27_556") for _, card in r["cards"][1])))
    for start, stop in [(1, 3), (3, 5), (5, 9), (9, 13), (13, float("inf"))]:
        report(f"Turn [{start},{stop})", (r for r in rows if start <= r["turn"] < stop))
    for low, high in [(0, 1), (1, 1000), (1000, 2000), (2000, 3000), (3000, 4000),
                      (4000, 5000), (5000, 10000), (10000, 10001)]:
        report(f"[{low},{high})/10k", (r for r in rows if low <= r["outcomes"][2] < high))
