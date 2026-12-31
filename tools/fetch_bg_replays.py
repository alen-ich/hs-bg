"""Select public Solo replay IDs for fetch_bg_replays.ps1."""
import argparse
import json
from pathlib import Path
from uuid import UUID


def sample(rows, build, count):
    # Round-robin by dominant tribe, preferring previously unseen heroes.
    groups = {}
    seen = set()
    for row in rows:
        key = str(UUID(row["review_id"]))
        if row["build"] != build or not row["complete"] or key in seen:
            continue
        groups.setdefault(row["dominant_tribe"] or "other", []).append(row)
        seen.add(key)
    heroes = set()
    result = []
    while len(result) < count:
        if not any(groups.values()):
            raise ValueError("Too few distinct complete games")
        for group in groups.values():
            if group:
                i = next((i for i, r in enumerate(group) if r["hero_card_id"] not in heroes), 0)
                row = group.pop(i)
                heroes.add(row["hero_card_id"])
                result.append(row)
                if len(result) == count:
                    break
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=int, default=258741)
    parser.add_argument("--holdout", action="store_true")
    parser.add_argument("--count", type=int, choices=range(1, 101), metavar="1..100", default=100)
    args = parser.parse_args()
    folder = Path(f"target/replays-{args.build}")
    folder.mkdir(parents=True, exist_ok=True)
    candidates = folder / "candidates.json"
    rows = json.loads(candidates.read_text(encoding="utf-8-sig"))
    if args.holdout:
        used = json.loads((folder / "sample.json").read_text(encoding="utf8"))
        ids = {r["review_id"] for r in used}
        hashes = {r["replay_sha256"] for r in used}
        rows = [r for r in rows if r["review_id"] not in ids and r["replay_sha256"] not in hashes]
        folder = folder.with_name(folder.name + "-holdout")
        folder.mkdir(exist_ok=True)
    selected = sample(rows, args.build, args.count)
    if len({r["replay_sha256"] for r in selected}) != len(selected):
        raise ValueError("Duplicate archive")
    manifest = folder / "sample.json"
    manifest.write_text(json.dumps(selected, indent=2), encoding="utf8")


if __name__ == "__main__":
    main()
