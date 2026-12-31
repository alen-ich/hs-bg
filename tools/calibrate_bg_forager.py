"""Summarize opponent Forager hand summons from a reference cohort."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
from random import Random
from statistics import mean, median, quantiles


def triggers(attack):
    return any(card.startswith("BG27_556") for card in attack["triggers"])


def scout_errors(folder):
    """Isolate first-pull stats for visible Scout + Choral, outside combat."""
    rng = Random(258741)
    with (folder / "combats.jsonl").open(encoding="utf8") as fights, (
        folder / "analysis.jsonl"
    ).open(encoding="utf8") as forecasts:
        for line, result in zip(fights, forecasts, strict=True):
            if not all(k in line for k in ("BG27_556", "BG32_330", "BG26_354e")):
                continue
            fight, row = json.loads(line), json.loads(result)
            if any(fight[k] != row[k] for k in ("match_id", "turn")):
                raise ValueError("Forecasts do not correspond to the combat file")
            cards = dict(row.get("cards", [[], []])[1])
            foragers = {i for i, c in cards.items() if (c or "").startswith("BG27_556")}
            owner = str(fight["owners"][1])
            entities = fight["entities"]
            hand = {i for i, _, t in entities if t.get("ZONE") == "HAND"
                    and t.get("CONTROLLER") == owner}
            if not foragers or any(i in cards and int(t.get("CREATOR", 0)) in foragers
                                   for i, _, t in entities):
                continue
            scouts = [(int(t["ATK"]) // mult, int(t["HEALTH"]) // mult)
                      for i, c, t in entities if i in cards and c.startswith("BG32_330")
                      and int(t.get("CREATOR", 0)) in hand for mult in [2 if c.endswith("_G") else 1]]
            slots = len(hand) - len(scouts)
            if not scouts or slots < 1:
                continue
            totals = {}
            for _, c, t in entities:
                target = int(t.get("ATTACHED", 0))
                if c == "BG26_354e" and (cards.get(target) or "").startswith("BG26_354"):
                    mult = 2 if cards[target].endswith("_G") else 1
                    totals[target] = [int(t.get(f"TAG_SCRIPT_DATA_NUM_{j}", 0)) // mult
                                      for j in (1, 2)]
            if not totals:
                continue
            remaining = [max(0, stat - sum(s[k] for s in scouts))
                         for k, stat in enumerate(totals[min(totals)])]
            known = max(scouts, key=lambda s: s[0])
            # Compare the Scout-only estimate to the median of the residual
            # split model. Do not consult subsequent frames to estimate stats.
            draws = []
            for _ in range(2000):
                cuts = sorted([0, 10000] + [rng.randrange(10000) for _ in range(slots - 1)])
                weight = max(b - a for a, b in zip(cuts, cuts[1:]))
                unseen = [(x * weight + 9999) // 10000 for x in remaining]
                draws.append(unseen if unseen[1] and unseen[0] > known[0] else known)
            estimate = list(map(median, zip(*draws)))
            attacks = fight["attacks"]
            for attack, following in zip(attacks, attacks[1:]):
                if not triggers(attack):
                    continue
                previous = {u[0] for u in attack["rows"][1]}
                board = following["rows"][1]
                new = [u for left, u in zip(board, board[1:])
                       if left[0] in foragers and u[0] not in previous]
                if len(new) == 1:
                    yield [abs(pred[k] - new[0][k+1]) for pred in (known, estimate) for k in (0, 1)]
                break


def observations(folder):
    groups = defaultdict(list)
    hands = defaultdict(Counter)
    with (folder / "combats.jsonl").open(encoding="utf8") as fights, (
        folder / "analysis.jsonl"
    ).open(encoding="utf8") as forecasts:
        for line, result in zip(fights, forecasts, strict=True):
            if "BG27_556" not in line:
                continue
            fight, row = json.loads(line), json.loads(result)
            if any(fight[k] != row[k] for k in ("match_id", "turn")):
                raise ValueError("Forecasts do not correspond to the combat file")
            board = row.get("cards", [[], []])[1]
            cards = [key or "" for _, key in board]
            if not any(k.startswith("BG27_556") for k in cards):
                continue
            attacks = fight["attacks"]
            turn = row["turn"]
            if len(board) == 7 and not any(k.startswith("BG26_354") for k in cards):
                owner = str(fight["owners"][1])
                n = sum(t.get("ZONE") == "HAND" and t.get("CONTROLLER") == owner
                        for _, _, t in fight["entities"])
                if n:
                    hands[turn >= 9, min(n, 3)][any(map(triggers, attacks))] += 1
            # Exclude any evidence of Choral, whose aggregate has a separate model.
            if "BG26_354" in line:
                continue
            for attack, following in zip(attacks, attacks[1:]):
                if not triggers(attack):
                    continue
                previous = {unit[0] for unit in attack["rows"][1]}
                added = [(a, h) for uid, a, h, _ in following["rows"][1] if uid not in previous]
                if len(added) == 1:
                    band = "early" if turn <= 8 else "mid" if turn <= 10 else "late"
                    groups[band].append(added[0])
    return groups, hands


def mid_deciles(rows):
    if len(rows) < 2:
        raise ValueError("Insufficient observations")
    return list(zip(*[[round(q) for q in quantiles(column, n=20)[::2]]
                      for column in zip(*rows)]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("--scout-errors", action="store_true")
    args = parser.parse_args()
    if args.scout_errors:
        errors = list(scout_errors(args.reference))
        print("Observed", len(errors), "MAE atk/hp before and after",
              [round(mean(column), 2) for column in zip(*errors)])
        raise SystemExit
    groups, hands = observations(args.reference)
    for band in ("early", "mid", "late"):
        print(band, len(groups[band]), mid_deciles(groups[band]))
    for (late, size), counts in sorted(hands.items()):
        print("turn 9+" if late else "turn 1-8", "cards", "3+" if size == 3 else size,
              "no trigger", counts[False], "of", counts.total())
