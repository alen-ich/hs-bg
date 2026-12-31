"""Convert Firestone HSReplay Solo ZIPs or XML files to anonymized combat JSONL."""
import argparse
from collections import Counter
import hashlib
import json
import re
from pathlib import Path
from uuid import UUID
import xml.etree.ElementTree as ET
import zipfile

# Numeric GameTag IDs in build 258741. Preserve absence separately from zero.
TAGS = {
    2: "TAG_SCRIPT_DATA_NUM_1", 3: "TAG_SCRIPT_DATA_NUM_2", 20: "TURN",
    27: "HERO_ENTITY", 30: "PLAYER_ID", 40: "ATTACHED", 44: "DAMAGE",
    45: "HEALTH", 47: "ATK", 49: "ZONE", 50: "CONTROLLER", 189: "WINDFURY",
    190: "TAUNT", 191: "STEALTH", 194: "DIVINE_SHIELD", 200: "CARDRACE",
    202: "CARDTYPE", 217: "DEATHRATTLE", 263: "ZONE_POSITION", 292: "ARMOR",
    363: "POISONOUS", 849: "MAGNETIC", 1085: "REBORN", 1360: "NEXT_OPPONENT_PLAYER_ID",
    1373: "PLAYER_LEADERBOARD_PLACE", 1377: "PLAYER_TECH_LEVEL", 1440: "TECH_LEVEL",
    1844: "BACON_BLOODGEMBUFFATKVALUE", 2089: "BACON_COMBAT_DAMAGE_CAP",
    2827: "BACON_BLOODGEMBUFFHEALTHVALUE", 2853: "VENOMOUS",
    3403: "BACON_COMBAT_DAMAGE_CAP_ENABLED", 3989: "TAVERN_SPELL_ATTACK_INCREASE",
    3990: "TAVERN_SPELL_HEALTH_INCREASE",
    2519: "BACON_EVOLUTION_CARD_ID", 2889: "TAG_SCRIPT_DATA_NUM_3",
    4906: "BACON_EVOLUTION_CARD_OVERWRITE_ATK", 4907: "BACON_EVOLUTION_CARD_OVERWRITE_HEALTH",
    534: "QUEST_PROGRESS", 535: "QUEST_PROGRESS_TOTAL",
    2897: "BACON_GLOBAL_ANOMALY_DBID",
    313: "CREATOR",
    471: "MODULAR_ENTITY_PART_1", 472: "MODULAR_ENTITY_PART_2",
    4983: "RESILIENT", 3088: "3088",  # Tavern spells cast so far
}
ENUMS = {
    49: {1: "PLAY", 3: "HAND", 6: "SETASIDE", 7: "SECRET"},
    202: {3: "HERO", 4: "MINION", 5: "SPELL", 10: "HERO_POWER"},
    200: {11: "UNDEAD", 14: "MURLOC", 15: "DEMON", 17: "MECHANICAL", 20: "BEAST",
          21: "TOTEM", 23: "PIRATE", 24: "DRAGON", 26: "ALL", 18: "ELEMENTAL",
          43: "QUILBOAR", 92: "NAGA", 126: "ABERRATION"},
}
LIMIT = 40_000_000


def load_game(path):
    if path.suffix.lower() == ".zip":
        with zipfile.ZipFile(path) as z, z.open("replay.xml") as f:
            data = f.read(LIMIT + 1)
    else:
        with path.open("rb") as f:
            data = f.read(LIMIT + 1)
    if len(data) > LIMIT or b"<!DOCTYPE" in data or b"\x00" in data:
        raise ValueError("Expected bounded UTF-8 XML without DTD")
    # Some exports contain unescaped ampersands or quotes in the display name.
    # Drop only this unused Player field. Malformed combat data still fails.
    data = re.sub(rb'(<Player\b[^<>]*?\sname=")[^<>]*?"(?=\s+[\w:-]+="|\s*/?>)', rb'\1"', data)
    data = re.sub(rb'<InitialName>[^<>]*</InitialName>', b'', data)
    root = ET.fromstring(data)
    games = root.findall("Game")
    if root.tag != "HSReplay" or len(games) != 1 or games[0].get("gameType") != "23":
        raise ValueError("Expected one Solo Battlegrounds game")
    if games[0].get("buildNumber") != "258741":
        raise ValueError("Unsupported client build")
    return games[0]


def parse(game, key):
    game_id = int(game.find("GameEntity").get("id"))
    players = game.findall("Player")
    local, = [p for p in players if p.get("isMainPlayer") == "true"]
    dummy, = [p for p in players if p.find("Tag[@tag='1349'][@value='1']") is not None]
    owners = [int(p.get("playerID")) for p in (local, dummy)]
    ids = [int(p.get("id")) for p in (local, dummy)]
    cards, tags, active = {}, {}, set()
    marked, pending = set(), {}
    salvaged = {}

    def update(eid, tag, value):
        if tag == 263 and value == 0 and current is not None and not current["attacks"]:
            old = tags.get(eid, {})
            if old.get(49) == 1 and old.get(202) == 4 and old.get(50) in owners:
                for other in active:
                    if (cards.get(other) in ("BG31_999", "BG31_999_G")
                            and tags[other].get(49) == 1 and tags[other].get(50) == old[50]
                            and old.get(263, 0) > 0 and tags[other].get(263) == old[263]):
                        salvaged[other] = entity(eid)
        if tag == 40 and cards.get(eid) == "BG25_HERO_103pe":
            marked.add(value)
        if tag == 49 and value == 4 and eid in marked and current is not None and not current["attacks"]:
            old = tags.get(eid, {})
            if old.get(49) == 1 and old.get(50) in owners:
                # The revealed target's stats are reset in the graveyard.
                # Keep the public pre-death frame for the delayed return.
                pending[old[50]] = entity(eid)
        if tag in TAGS or tag == 1349:
            tags.setdefault(eid, {})[tag] = value
        if tag in (49, 313):
            zone = tags[eid].get(49)
            creator = cards.get(tags[eid].get(313))
            if zone in (1, 3, 7) or (zone == 6 and creator in (
                    "BG25_HERO_103p", "BG31_999", "BG31_999_G", "BG35_MagicItem_732")):
                active.add(eid)
            else:
                active.discard(eid)

    def boards():
        rows = [[], []]
        for eid in active:
            t = tags[eid]
            if t.get(49) == 1 and t.get(202) == 4 and t.get(263, 0) > 0 and t.get(50) in owners:
                rows[owners.index(t[50])].append(eid)
        for row in rows:
            row.sort(key=lambda eid: tags[eid][263])
        return rows

    def entity(eid):
        t = tags.get(eid, {})
        # Keep only occupancy for an opponent's hand. Its contents must not
        # influence a forecast even if the archive contains additional data.
        if t.get(49) == 3 and t.get(50) == owners[1]:
            return [eid, "", {"ZONE": "HAND", "CONTROLLER": str(owners[1]),
                              "ZONE_POSITION": str(t.get(263, 0))}]
        fields = {TAGS[k]: str(ENUMS.get(k, {}).get(v, v))
                  for k, v in tags.get(eid, {}).items() if k in TAGS}
        return [eid, cards.get(eid, ""), fields]

    def unit(eid):
        t = tags[eid]
        return [eid, t.get(47, 0), t.get(45, 0) - t.get(44, 0), t.get(194, 0)]

    def opening():
        # Freeze everything the live engine needs before reading the attack's children.
        keep = set(ids + [game_id])
        for eid in active:
            t = tags[eid]
            if (t.get(202) in (3, 4, 10, 40, 44) or t.get(40) or t.get(49) in (3, 7)
                    or "Anomaly" in cards.get(eid, "")):
                keep.add(eid)
        return [entity(e) for e in sorted(keep)]

    current = None
    started = False
    for node in game.iter():
        kind = node.tag
        if kind == "GameEntity":
            # After a reconnect Firestone places both players' tag groups inside
            # a fresh GameEntity. Never splice an interrupted combat to the
            # next tavern or carry old board slots across this boundary.
            if started:
                if current is not None:
                    current["interrupted"] = True
                    yield current
                    current = None
                tags.clear()
                cards.clear()
                active.clear()
                marked.clear()
                pending.clear()
                salvaged.clear()
            started = True
            eid = game_id
            for t in node.findall("Tag"):
                tag, value = int(t.get("tag")), int(t.get("value"))
                if tag == 50 and value in owners:
                    eid = ids[owners.index(value)]
                update(eid, tag, value)
            continue
        if kind in ("Player", "FullEntity", "ShowEntity", "ChangeEntity"):
            eid = int(node.get("id") or node.get("entity"))
            if kind == "FullEntity":
                active.discard(eid)
                tags.pop(eid, None)
                cards.pop(eid, None)
            if node.get("cardID"):
                cards[eid] = node.get("cardID")
            for t in node.findall("Tag"):
                update(eid, int(t.get("tag")), int(t.get("value")))
        elif kind == "HideEntity":
            update(int(node.get("entity")), 49, int(node.get("zone")))
        elif kind == "TagChange":
            eid, tag, value = (int(node.get(k)) for k in ("entity", "tag", "value"))
            # A deity's definition keeps growing while Pack Tactics fixes
            # the copy at 3/3. Only ordinary changes alter its combat body.
            if (tag in (45, 47) and node.get("defChange", "").strip()
                    and cards.get(tags.get(eid, {}).get(313)) == "TB_Bacon_Secrets_15"):
                continue
            update(eid, tag, value)
            if eid != game_id:
                continue
            if tag == 1522 and value == 1:
                pending.clear()
                salvaged.clear()
                if current is not None:
                    yield current
                current = dict(match_id=key, game=game_id, owners=owners, players=ids,
                               turn=tags[ids[0]].get(20, 0), attacks=[], actual=None,
                               entities=[], empty=False)
            elif current is not None:
                if tag == 3534 and value == 0:
                    current["empty"] = not any(boards())
                elif tag == 1347 and value == 1:
                    if current["empty"] and current["actual"] is None:
                        current["actual"] = 2
                    yield current
                    current = None
                elif tag == 1522 and value == 0:
                    yield current
                    current = None
                elif tag == 37 and value and current["attacks"]:
                    event = current["attacks"][-1]
                    if not event["target"]:
                        event["target"] = value
        elif kind == "Block" and current is not None:
            eid = int(node.get("entity", 0))
            t = tags.get(eid, {})
            if node.get("type") == "1":
                if t.get(202) == 3 and t.get(50) in owners:
                    current["actual"] = owners.index(t[50])
                elif current["actual"] is None:
                    if not current["attacks"]:
                        current["entities"] = opening()
                        current["pending"] = list(pending.values())
                        current["salvaged"] = list(salvaged.items())
                        current["turn"] = tags[ids[0]].get(20, 0)
                    current["attacks"].append(dict(attacker=eid, target=0,
                        rows=[[unit(x) for x in row] for row in boards()],
                        card=cards.get(eid, ""), triggers=[]))
            elif (node.get("type") == "5" and current["attacks"] and eid in cards
                  and not cards[eid].startswith(("PET_", "TB_BaconShop_8P_PlayerE"))):
                effects = current["attacks"][-1]["triggers"]
                if cards[eid] not in effects:
                    effects.append(cards[eid])
    if current is not None:
        yield current


def files(folder):
    manifest = folder / "sample.json"
    if manifest.exists():
        for row in json.loads(manifest.read_text(encoding="utf8")):
            key = str(UUID(row["review_id"]))
            yield folder / (key + ".zip"), row["replay_sha256"]
    else:
        for path in sorted(folder.iterdir()):
            if path.suffix.lower() in (".xml", ".zip"):
                yield path, None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, nargs="?", default=Path("target/replays-258741"))
    folder = parser.parse_args().folder
    stats = Counter()
    seen = set()
    temp = folder / "combats.jsonl.tmp"
    with temp.open("w", encoding="utf8") as out:
        for path, expected in files(folder):
            with path.open("rb") as src:
                digest = hashlib.file_digest(src, "sha256").hexdigest()
            if expected and expected != digest:
                raise ValueError(f"Checksum mismatch: {path}")
            if digest in seen:
                continue
            seen.add(digest)
            game = load_game(path)
            for fight in parse(game, digest[:16]):
                stats["phases"] += 1
                if fight.get("interrupted"):
                    stats["interrupted"] += 1
                    continue
                if not fight["attacks"]:
                    stats["no minion attacks"] += 1
                    continue
                stats[str(fight["actual"])] += 1
                stats["attacks"] += len(fight["attacks"])
                stats["unknown targets"] += sum(not a["target"] for a in fight["attacks"])
                print(json.dumps(fight, separators=(",", ":")), file=out)
            stats["games"] += 1
            if stats["games"] % 20 == 0:
                print(stats, flush=True)
    if not stats["attacks"]:
        raise ValueError("No fights extracted")
    temp.replace(folder / "combats.jsonl")
    (folder / "import.json").write_text(json.dumps(stats, indent=2), encoding="utf8")
    print(stats)


if __name__ == "__main__":
    main()
