"""Check a captured Manacost snapshot against hero offers from a local replay."""

import argparse
import json
from pathlib import Path


METRICS = {"avg_placement": (1, 8), "top4_rate": (0, 100), "top1_rate": (0, 100)}


def load(path):
    with path.open(encoding="utf-8-sig") as source:
        return json.load(source)


def valid_metric(value, minimum, maximum):
    return type(value) in (float, int) and minimum <= value <= maximum


def inspect_offers(replay, catalogue, snapshot):
    cards = {card["id"]: card for card in catalogue}
    cards_by_dbf = {card["dbfId"]: card for card in catalogue if "dbfId" in card}
    stats = {row["hero_id"]: row for row in snapshot["data"]}

    result = []
    for offer in replay["hero_offers"]:
        offered_id = offer["card"]
        card = cards.get(offered_id, {})
        parent = card.get("battlegroundsSkinParentId")
        hero = cards_by_dbf.get(parent, {}) if parent is not None else card
        hero_id = hero.get("id") if hero.get("battlegroundsHero") else None
        row = stats.get(hero_id)
        identity_matches = row is not None and row.get("dbf_id") == hero.get("dbfId")
        available = {
            metric: identity_matches and valid_metric(row.get(metric), minimum, maximum)
            for metric, (minimum, maximum) in METRICS.items()
        }
        result.append({
            "position": offer["position"],
            "offered_id": offered_id,
            "base_hero_id": hero_id,
            "base_hero_dbf_id": hero.get("dbfId") if hero_id else None,
            "stats_identity_verified": identity_matches,
            "metrics_available": available,
        })
    return sorted(result, key=lambda offer: offer["position"] or 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("replay", type=Path)
    parser.add_argument("catalogue", type=Path)
    parser.add_argument("snapshot", type=Path)
    args = parser.parse_args()
    try:
        replay = load(args.replay)
        catalogue = load(args.catalogue)
        snapshot = load(args.snapshot)
        offers = inspect_offers(replay, catalogue, snapshot)
        meta = snapshot["meta"]
        print(json.dumps({
            "catalogue_build_requested_by_replay": replay["build"],
            "source": meta.get("source_id"),
            "mmr": meta.get("mmr"),
            "period": meta.get("period"),
            "fetched_at": meta.get("fetched_at"),
            "stale": meta.get("stale"),
            "offers": offers,
        }, indent=2))
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
