"""Offline fixture tests for the HSReplay importer."""
import tempfile
import json
import unittest
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

from import_bg_replays import load_game, parse
from check_bg_draws import draw_weight, load as load_forecasts, summary


class DrawCalibrationTests(unittest.TestCase):
    def test_draw_odds_preserve_certain_outcomes(self):
        rows = [dict(match_id=i, actual=a, outcomes=o) for i, (a, o) in enumerate([
            (2, [0, 0, 10000]), (0, [10000, 0, 0]),
            (2, [2500, 5000, 2500]), (1, [2500, 5000, 2500]),
        ])]
        weight = draw_weight(rows)
        self.assertAlmostEqual(weight, 3.0)
        self.assertAlmostEqual(summary(rows, weight=weight)[3], 2.0)
        with self.assertRaises(ValueError):
            draw_weight(rows[:2])

    def test_conditional_draws_renormalize_and_games_are_clusters(self):
        rows = [
            dict(match_id="a", actual=2, outcomes=[2000, 6000, 2000]),
            dict(match_id="a", actual=1, outcomes=[0, 10000, 0]),
            dict(match_id="b", actual=0, outcomes=[6000, 2000, 2000]),
        ]
        self.assertEqual(summary(rows)[:4], (3, 2, 1, 0.4))
        n, m, actual, expected, gap, margin, brier = summary(rows, nonloss=True)
        self.assertEqual((n, m, actual, expected, gap), (2, 2, 1, 0.75, 0.125))
        self.assertAlmostEqual(margin, 1.96 * 0.375)
        self.assertAlmostEqual(brier, 0.15625)

    def test_duplicate_turns_are_rejected_and_unconfirmed_outcomes_ignored(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "analysis.jsonl"
            row = dict(match_id="a", turn=1, actual=None)
            path.write_text(json.dumps(row), encoding="utf8")
            self.assertEqual(list(load_forecasts([path])), [])
            with self.assertRaises(ValueError):
                list(load_forecasts([path, path]))


START = """<GameEntity id="1"/>
<Player id="2" playerID="4" isMainPlayer="true" name="private">
<Tag tag="20" value="3"/></Player>
<Player id="3" playerID="9"><Tag tag="1349" value="1"/></Player>
<TagChange entity="1" tag="1522" value="1"/>"""
SWING = """<Block type="1" entity="40">
<TagChange entity="1" tag="37" value="41"/>
<TagChange entity="41" tag="44" value="2"/></Block>"""


def minion(eid, owner):
    return f"""<FullEntity id="{eid}" cardID="TEST">
<Tag tag="50" value="{owner}"/><Tag tag="49" value="1"/>
<Tag tag="202" value="4"/><Tag tag="263" value="1"/>
<Tag tag="47" value="2"/><Tag tag="45" value="2"/></FullEntity>"""


def fights(events):
    game = ET.fromstring("<Game>" + START + minion(40, 4) + minion(41, 9) + events + "</Game>")
    return list(parse(game, "test"))


class ReplayTests(unittest.TestCase):
    def test_pack_copy_uses_effective_stats_not_the_deity_definition(self):
        battle, = fights("""
            <FullEntity id="50" cardID="TB_Bacon_Secrets_15"/>
            <TagChange entity="41" tag="313" value="50"/>
            <TagChange entity="41" tag="47" value="3"/>
            <TagChange entity="41" tag="45" value="3"/>
            <TagChange entity="41" tag="47" value="19" defChange=" DEF CHANGE"/>
            <TagChange entity="41" tag="45" value="10" defChange=" DEF CHANGE"/>
        """ + SWING + SWING)
        self.assertEqual(battle["attacks"][0]["rows"][1], [[41, 3, 3, 0]])
        self.assertEqual(battle["attacks"][1]["rows"][1], [[41, 3, 1, 0]])

    def test_salvager_keeps_public_victim_before_stats_reset(self):
        events = minion(50, 9).replace("TEST", "BG31_999")
        events += minion(51, 9) + """
            <TagChange entity="51" tag="47" value="133"/>
            <TagChange entity="51" tag="263" value="0"/>
            <TagChange entity="51" tag="49" value="4"/>
            <TagChange entity="51" tag="47" value="2"/>"""
        battle, = fights(events + SWING)
        (source, (victim, _, tags)), = battle["salvaged"]
        self.assertEqual((source, victim, tags["ATK"]), (50, 51, "133"))
        self.assertNotIn(51, [eid for eid, _, _ in battle["entities"]])

    def test_rewards_and_soul_trinket_are_visible_at_first_attack(self):
        battle, = fights("""<FullEntity id="50" cardID="BG27_Reward_803">
            <Tag tag="202" value="40"/><Tag tag="49" value="1"/></FullEntity>
            <FullEntity id="51" cardID="BG35_MagicItem_732">
            <Tag tag="202" value="44"/><Tag tag="49" value="1"/></FullEntity>
            <FullEntity id="52" cardID="TEST">
            <Tag tag="202" value="4"/><Tag tag="49" value="6"/>
            <Tag tag="313" value="51"/></FullEntity>""" + SWING)
        self.assertTrue({50, 51, 52}.issubset({i for i, _, _ in battle["entities"]}))

    def test_salvager_keeps_only_its_own_set_aside_copy(self):
        events = minion(50, 4).replace("TEST", "BG31_999")
        for eid, source in [(51, 50), (52, 41)]:
            events += f"""<FullEntity id="{eid}" cardID="BG28_304">
                <Tag tag="49" value="6"/><Tag tag="50" value="4"/>
                <Tag tag="202" value="4"/><Tag tag="313" value="{source}"/>
                <Tag tag="471" value="98735"/><Tag tag="472" value="104612"/>
                </FullEntity>"""
        battle, = fights(events + SWING)
        items = {eid: tags for eid, _, tags in battle["entities"]}
        self.assertNotIn(52, items)
        self.assertEqual(items[51]["MODULAR_ENTITY_PART_1"], "98735")
        self.assertEqual(items[51]["CREATOR"], "50")
        self.assertEqual(items[51]["ZONE"], "SETASIDE")

    def test_delayed_return_preserves_public_stats_before_graveyard_reset(self):
        battle, = fights("""<FullEntity id="51" cardID="BG25_HERO_103p">
            <Tag tag="202" value="10"/><Tag tag="50" value="9"/><Tag tag="49" value="1"/></FullEntity>
            <FullEntity id="52" cardID="BG30_MagicItem_442">
            <Tag tag="202" value="44"/><Tag tag="49" value="1"/></FullEntity>""" +
            minion(60, 9) + """<FullEntity id="61" cardID="BG25_HERO_103pe">
            <Tag tag="40" value="60"/></FullEntity>
            <TagChange entity="60" tag="47" value="55"/>
            <TagChange entity="60" tag="49" value="4"/>
            <TagChange entity="60" tag="47" value="2"/>
            <TagChange entity="41" tag="4983" value="1"/>""" + SWING)
        self.assertEqual(battle["pending"][0][2]["ATK"], "55")
        items = {e: tags for e, _, tags in battle["entities"]}
        self.assertNotIn(60, items)
        self.assertIn(51, items)
        self.assertIn(52, items)
        self.assertEqual(items[41]["RESILIENT"], "1")

    def test_active_secrets_and_masked_hand_at_first_attack(self):
        battle, = fights("""<FullEntity id="55" cardID="KNOWN">
            <Tag tag="49" value="7"/><Tag tag="50" value="4"/></FullEntity>
            <FullEntity id="56" cardID="EXPIRED"><Tag tag="49" value="7"/></FullEntity>
            <TagChange entity="56" tag="49" value="4"/>
            <FullEntity id="57" cardID="HIDDEN"><Tag tag="50" value="9"/>
            <Tag tag="49" value="3"/><Tag tag="263" value="2"/>
            <Tag tag="47" value="99"/></FullEntity>""" + SWING +
            '<TagChange entity="55" tag="49" value="4"/>')
        items = {eid: (card, tags) for eid, card, tags in battle["entities"]}
        self.assertEqual(items[55], ("KNOWN", {"ZONE": "SECRET", "CONTROLLER": "4"}))
        self.assertNotIn(56, items)
        self.assertEqual(items[57], ("", {"ZONE": "HAND", "CONTROLLER": "9", "ZONE_POSITION": "2"}))

    def test_ignore_invalid_display_name_only(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "game.xml"
            xml = ('<HSReplay><Game gameType="23" buildNumber="258741">'
                   '<Player id="1" name="A&B"><InitialName>A&B</InitialName></Player>'
                   '<FullEntity id="40" cardID="TEST"/></Game></HSReplay>')
            path.write_text(xml, encoding="utf8")
            self.assertEqual(load_game(path).find("Player").get("name"), "")
            path.write_text(xml.replace('name="A&B"', 'name="A "B" C" isMainPlayer="true"'), encoding="utf8")
            player = load_game(path).find("Player")
            self.assertEqual((player.get("name"), player.get("isMainPlayer")), ("", "true"))
            path.write_text(xml.replace("TEST", "A&B"), encoding="utf8")
            with self.assertRaises(ET.ParseError):
                load_game(path)

    def test_no_lookahead_or_player_names(self):
        battle, = fights(SWING + """<FullEntity id="99" cardID="HERO">
            <Tag tag="202" value="3"/><Tag tag="50" value="9"/></FullEntity>
            <Block type="1" entity="99"/>""")
        self.assertEqual(battle["actual"], 1)
        self.assertEqual(battle["attacks"][0]["target"], 41)
        self.assertEqual(battle["attacks"][0]["rows"][1][0][2], 2)
        self.assertNotIn("DAMAGE", str(battle["entities"]))
        self.assertNotIn("private", str(battle))

    def test_draw_requires_confirmation(self):
        end = SWING + """<HideEntity entity="40" zone="4"/>
            <HideEntity entity="41" zone="4"/>
            <TagChange entity="1" tag="3534" value="0"/>"""
        self.assertIsNone(fights(end)[0]["actual"])
        self.assertEqual(fights(end + '<TagChange entity="1" tag="1347" value="1"/>')[0]["actual"], 2)

    def test_reconnect_clears_stale_slots(self):
        reset = """<GameEntity id="1"><Tag tag="50" value="4"/>
        <Tag tag="20" value="4"/></GameEntity><TagChange entity="1" tag="1522" value="1"/>"""
        old, new = fights(SWING + reset + minion(42, 4) + minion(43, 9)
                          + SWING.replace("40", "42").replace("41", "43"))
        self.assertTrue(old["interrupted"])
        self.assertEqual(new["turn"], 4)
        self.assertEqual(new["attacks"][0]["rows"], [[[42, 2, 2, 0]], [[43, 2, 2, 0]]])

    def test_rejects_wrong_build_and_doctype(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "game.zip"
            for payload in ('<HSReplay><Game gameType="23" buildNumber="1"/></HSReplay>',
                            '<!DOCTYPE foo><HSReplay/>'):
                with zipfile.ZipFile(path, "w") as archive:
                    archive.writestr("replay.xml", payload)
                with self.assertRaises(ValueError):
                    load_game(path)


if __name__ == "__main__":
    unittest.main()
