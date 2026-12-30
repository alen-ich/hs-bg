"""Offline diagnostic for one Battlegrounds match from CREATE_GAME."""

import argparse
import json
import re
from pathlib import Path


TAG = re.compile(r"tag=(\w+) value=(\S+)")
CHANGE = re.compile(r"(?:TAG_CHANGE|HIDE_ENTITY -) Entity=(.*?) tag=(\w+) value=(\S+)")
CREATE = re.compile(r"FULL_ENTITY - Creating ID=(\d+) CardID=(\S*)")
UPDATE = re.compile(r"(?:FULL_ENTITY|SHOW_ENTITY|CHANGE_ENTITY) - Updating Entity=(.*?) CardID=(\S*)")
CHOICE = re.compile(r"id=(\d+) Player=(.*?) TaskList=\S* ChoiceType=MULLIGAN\b")
OFFER = re.compile(r"Entities\[\d+\]=(\[.*\])")
ENTITY_ID = re.compile(r" id=(\d+) zone=")
CARD_ID = re.compile(r"\bcardId=(\S*) player=")


def reference_id(reference):
    if reference.isdecimal():
        return int(reference)
    match = ENTITY_ID.search(reference)
    return int(match[1]) if match else None


def offer_card(reference):
    card = CARD_ID.search(reference)
    position = re.search(r" zonePos=(\d+) ", reference)
    player = re.search(r" player=(\d+)\]$", reference)
    return {
        "entity": reference_id(reference),
        "card": (card[1] or None) if card else None,
        "position": int(position[1]) if position else None,
        "player": int(player[1]) if player else None,
    }


class Replay:
    def __init__(self):
        self.entities = {}
        self.players = {}
        self.game = None
        self.local = None
        self.local_name = None
        self.dummy = None
        self.hero_choice = None
        self.hero_offers = []
        self.chosen_hero = None
        self.game_type = None
        self.build = None
        self.ended = False
        self.recruit = []
        self.combats = []
        self.combat_snapshot_taken = False
        self.opponent = None

    def entity(self, entity_id):
        return self.entities.setdefault(entity_id, {"card": None, "tags": {}})

    def tags(self, entity_id):
        return self.entities.get(entity_id, {}).get("tags", {})

    def apply_tag(self, entity_id, tag, value):
        self.entity(entity_id)["tags"][tag] = value
        if tag == "BACON_DUMMY_PLAYER" and value == "1":
            self.dummy = self.tags(entity_id).get("PLAYER_ID")
        if entity_id == self.game:
            if tag == "BACON_IN_COMBAT_PHASE" and value == "1":
                self.combat_snapshot_taken = False
                self.opponent = None
            if (tag, value) in {("STATE", "COMPLETE"), ("STEP", "FINAL_GAMEOVER")}:
                self.ended = True
        if tag == "BACON_CURRENT_COMBAT_PLAYER_ID" and value != "0" and value != self.local:
            self.opponent = value

    def row(self, controller, card_types):
        if controller is None:
            return []
        result = []
        for entity_id, entity in self.entities.items():
            tags = entity["tags"]
            if (
                tags.get("CONTROLLER") != controller or tags.get("ZONE") != "PLAY"
                or tags.get("CARDTYPE") not in card_types or int(tags.get("ZONE_POSITION", "0")) <= 0
            ):
                continue
            result.append({
                "entity": entity_id,
                "card": entity["card"],
                "slot": int(tags["ZONE_POSITION"]),
                "type": tags["CARDTYPE"],
                "cost_tag": tags.get("COST"),
                "bg_cost_override_tag": tags.get("BACON_OVERRIDE_BG_COST"),
                "attack": tags.get("ATK"),
                "health_tag": tags.get("HEALTH"),
                "damage": tags.get("DAMAGE"),
                "race_tag": tags.get("CARDRACE"),
                "pool_minion": tags.get("IS_BACON_POOL_MINION") == "1",
            })
        return sorted(result, key=lambda item: item["slot"])

    def snapshot(self, line):
        player = self.tags(self.players.get(self.local))
        turn = player.get("TURN")
        if not turn or not self.chosen_hero:
            return
        game = self.tags(self.game)
        if game.get("BACON_IN_COMBAT_PHASE") == "1" or game.get("BOARD_VISUAL_STATE") == "2":
            return
        hero = self.tags(int(player.get("HERO_ENTITY", "0")))
        resources = player.get("RESOURCES")
        gold = (
            int(resources) + int(player.get("TEMP_RESOURCES", "0")) - int(player.get("RESOURCES_USED", "0"))
            if resources is not None else None
        )
        self.recruit.append({
            "line": line,
            "turn": int(turn),
            "tier": player.get("PLAYER_TECH_LEVEL", hero.get("PLAYER_TECH_LEVEL")),
            "gold": gold,
            "shop": self.row(self.dummy, {"MINION", "BATTLEGROUND_SPELL"}),
            "board": self.row(self.local, {"MINION"}),
        })

    def first_attack(self, line):
        player = self.tags(self.players.get(self.local))
        if (
            self.combat_snapshot_taken or self.opponent is None
            or self.tags(self.game).get("BACON_IN_COMBAT_PHASE") != "1"
            or "TURN" not in player
        ):
            return
        self.combat_snapshot_taken = True
        self.combats.append({
            "line": line,
            "observed_turn": int(player["TURN"]),
            "opponent_player_id": int(self.opponent),
            "board": self.row(self.dummy, {"MINION"}),
        })

    def power(self, event, line, current):
        if match := re.match(r"GameEntity EntityID=(\d+)", event):
            self.game = int(match[1])
            return self.game
        if match := re.match(r"Player EntityID=(\d+) PlayerID=(\d+)", event):
            self.players[match[2]] = int(match[1])
            return int(match[1])
        if match := CREATE.fullmatch(event):
            entity_id = int(match[1])
            self.entity(entity_id)["card"] = match[2] or None
            return entity_id
        if match := UPDATE.fullmatch(event):
            entity_id = reference_id(match[1])
            if entity_id is not None:
                self.entity(entity_id)["card"] = match[2] or None
            return entity_id
        if match := CHANGE.fullmatch(event):
            reference = match[1]
            if reference == "GameEntity":
                entity_id = self.game
            elif reference == self.local_name:
                entity_id = self.players.get(self.local)
            else:
                entity_id = reference_id(reference)
            if entity_id is not None:
                self.apply_tag(entity_id, match[2], match[3])
            elif match[2] == "BACON_CURRENT_COMBAT_PLAYER_ID" and match[3] not in ("0", self.local):
                self.opponent = match[3]
        elif (match := TAG.fullmatch(event)) and current is not None:
            self.apply_tag(current, match[1], match[2])
            return current
        elif event.startswith("BLOCK_START BlockType=ATTACK "):
            self.first_attack(line)
        return None


def replay(path):
    state = Replay()
    started = False
    current = None
    is_mulligan = False
    is_chosen_hero = False
    with path.open(encoding="utf-8-sig", errors="replace") as source:
        for line, text in enumerate(source, 1):
            prefix, separator, event = text.partition(" - ")
            if not separator:
                continue
            event = event.strip()
            if prefix.endswith(" GameState.DebugPrintPower()"):
                if event == "CREATE_GAME":
                    if started:
                        break
                    started = True
                if started:
                    current = state.power(event, line, current)
            elif started and prefix.endswith(" GameState.DebugPrintGame()"):
                if event.startswith("GameType="):
                    state.game_type = event.split("=", 1)[1]
                elif event.startswith("BuildNumber="):
                    state.build = event.split("=", 1)[1]
            elif started and prefix.endswith(" GameState.DebugPrintEntityChoices()"):
                if match := CHOICE.match(event):
                    state.hero_choice, state.local_name = match.groups()
                    state.hero_offers.clear()
                    is_mulligan = True
                elif event.startswith("id="):
                    is_mulligan = False
                elif is_mulligan and (match := OFFER.fullmatch(event)):
                    card = offer_card(match[1])
                    if card["player"] is not None:
                        state.local = str(card["player"])
                    state.hero_offers.append({"line": line, "choice": state.hero_choice, **card})
            elif started and prefix.endswith(" GameState.DebugPrintEntitiesChosen()"):
                if event.startswith("id="):
                    is_chosen_hero = event.split()[0] == f"id={state.hero_choice}"
                elif is_chosen_hero and (match := OFFER.fullmatch(event)):
                    state.chosen_hero = {"line": line, **offer_card(match[1])}
            elif started and prefix.endswith(" GameState.DebugPrintOptions()") and re.fullmatch(r"id=\d+", event):
                state.snapshot(line)
    if not started or not (state.game_type or "").startswith("GT_BATTLEGROUNDS") or state.chosen_hero is None:
        raise ValueError("Expected a Battlegrounds log starting at CREATE_GAME with a local hero selection")
    return {
        "session": path.parent.name,
        "game_type": state.game_type,
        "build": state.build,
        "end_seen": state.ended,
        "hero_offers": state.hero_offers,
        "chosen_hero": state.chosen_hero,
        "recruit": state.recruit,
        "combats": state.combats,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("power_log", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.power_log), indent=2))
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
