import pathlib, sys, tempfile, unittest
sys.path.insert(0, str(pathlib.Path(__file__).parent))
import stage_server, stages


class LogParsing(unittest.TestCase):
    def test_done(self):
        r = stages.parse_log("[00:01] x\ndone: all materials are carried or stored\n", 0)
        self.assertTrue(r["passed"])

    def test_done_korean(self):
        self.assertTrue(stages.parse_log("완료: 모든 재료를 가졌거나 보관했습니다", 0)["passed"])

    def test_death_fails(self):
        r = stages.parse_log("done: x\n[01:00] the bot died\n", 0)
        self.assertTrue(r["died"]); self.assertFalse(r["passed"])

    def test_stuck_and_exit(self):
        self.assertFalse(stages.parse_log("stuck: no path", 4)["passed"])
        self.assertFalse(stages.parse_log("done: x", 4)["passed"])
        self.assertTrue(stages.parse_log("stopped (deadline); run again", 5)["stopped"])

    def test_streak(self):
        self.assertEqual(stages.streak_ok([1, 1, 0, 1, 1, 1]), (True, 3))
        self.assertEqual(stages.streak_ok([1, 1, 0, 1, 1]), (False, 2))

    def test_rods_from_the_bots_final_inventory_line(self):
        t = 'x "blaze_rod": 99' + chr(10) + 'done: y' + chr(10) + '  carried: {"arrow": 58, "blaze_rod": 7, "bow": 1}' + chr(10)
        self.assertEqual(stages.carried_in_log(t, "blaze_rod"), 7)
        self.assertEqual(stages.carried_in_log("no inventory line", "blaze_rod"), 0)

    def test_locate(self):
        self.assertEqual(stages.parse_locate("The nearest minecraft:fortress is at [-120, ~, 344] (50 blocks away)"), (-120, 344))
        self.assertIsNone(stages.parse_locate("Could not find"))


class FakeRcon:
    """Records commands; replies by substring match."""
    def __init__(self, replies=None):
        self.sent, self.replies = [], replies or {}

    def cmd(self, c):
        self.sent.append(c)
        return next((v for k, v in self.replies.items() if k in c), "")


class DragonCheck(unittest.TestCase):
    def test_no_dragon_entity_is_not_a_kill(self):
        r = FakeRcon({"advancement test": "StageBot does not have the advancement [End Kill]",
                      "entity": "Test failed"})
        self.assertFalse(stages.check_dragon(r, "StageBot"))
        self.assertFalse(any("entity" in c for c in r.sent))

    def test_advancement_is_the_kill(self):
        r = FakeRcon({"advancement test": "StageBot has the advancement [Free the End]"})
        self.assertTrue(stages.check_dragon(r, "StageBot"))
        self.assertEqual(r.sent, ["advancement test StageBot minecraft:end/kill_dragon"])


class IronLoadout(unittest.TestCase):
    def setUp(self):
        self.saved = (stages.GEAR_MODE, stages.ARMOR_WORN)

    def tearDown(self):
        stages.GEAR_MODE, stages.ARMOR_WORN = self.saved

    def kit(self, mode, worn=True):
        stages.GEAR_MODE, stages.ARMOR_WORN = mode, worn
        r = FakeRcon()
        stages.give_kit(r, "StageBot")
        return r.sent

    def test_default_is_the_diamond_kit(self):
        sent = self.kit("diamond")
        self.assertIn("give StageBot minecraft:diamond_sword 1", sent)
        self.assertFalse(any("iron_" in c and "replace" in c for c in sent))

    def test_iron_worn(self):
        sent = self.kit("iron", worn=True)
        for slot, it in (("head", "iron_helmet"), ("chest", "iron_chestplate"),
                         ("legs", "iron_leggings"), ("feet", "iron_boots")):
            self.assertIn(f"item replace entity StageBot armor.{slot} with minecraft:{it}", sent)
        self.assertIn("item replace entity StageBot weapon.offhand with minecraft:shield", sent)
        for want in ("give StageBot minecraft:iron_sword 1", "give StageBot minecraft:iron_pickaxe 1",
                     "give StageBot minecraft:bow 1", "give StageBot minecraft:arrow 64",
                     "give StageBot minecraft:cooked_beef 64"):
            self.assertIn(want, sent)
        self.assertFalse(any("diamond" in c for c in sent))
        self.assertFalse(any("fire_resistance" in c for c in sent))

    def test_iron_unworn_keeps_armor_in_inventory(self):
        sent = self.kit("iron", worn=False)
        self.assertIn("give StageBot minecraft:iron_helmet 1", sent)
        self.assertFalse(any("armor.head" in c for c in sent))
        self.assertIn("item replace entity StageBot weapon.offhand with minecraft:shield", sent)

    def test_cli_flags(self):
        saved = (stages.GEAR_MODE, stages.ARMOR_WORN)
        try:
            # port refusal returns before any RCON connection, and still records the parsed loadout
            self.assertEqual(stages.main(["--stage", "0", "--props", "x", "--port", "25575", "--bot", "b",
                                          "--gear", "iron", "--unworn"]), 2)
            self.assertEqual((stages.GEAR_MODE, stages.ARMOR_WORN), ("iron", False))
        finally:
            stages.GEAR_MODE, stages.ARMOR_WORN = saved


class Lag(unittest.TestCase):
    LINE = "[12:00:00] [Server thread/WARN]: Can't keep up! Is the server overloaded? Running 2534ms or 50 ticks behind"

    def test_counts_and_worst(self):
        text = self.LINE + "\n[12:00:10] [Server thread/INFO]: ok\n" + self.LINE.replace("2534", "900") + "\n"
        self.assertEqual(stages.lag_stats(text), {"lag_warnings": 2, "lag_max_ms": 2534})
        self.assertEqual(stages.lag_stats("nothing here"), {"lag_warnings": 0, "lag_max_ms": 0})

    def test_inconclusive_only_for_failed_runs_over_2000ms(self):
        self.assertTrue(stages.is_inconclusive(False, 2534))
        self.assertFalse(stages.is_inconclusive(False, 2000))
        self.assertFalse(stages.is_inconclusive(False, 1500))
        self.assertFalse(stages.is_inconclusive(True, 2534))

    def test_log_since_reads_only_new_lines(self):
        with tempfile.TemporaryDirectory() as t:
            p = pathlib.Path(t, "server.log")
            p.write_text("old line\n", encoding="utf-8")
            off = stages.log_offset(str(p))
            with open(p, "a", encoding="utf-8") as f:
                f.write(self.LINE + "\n")
            self.assertEqual(stages.lag_stats(stages.log_since(str(p), off))["lag_max_ms"], 2534)
            self.assertEqual(stages.log_since(str(pathlib.Path(t, "missing.log")), 0), "")


class PortRefusal(unittest.TestCase):
    def test_refuses(self):
        for a, b in ((25565, 25570), (25570, 25575), (25565, 25575)):
            with self.assertRaises(ValueError):
                stage_server.check_ports(a, b)

    def test_main_refuses_without_files(self):
        self.assertEqual(stage_server.main(["x", "--jar", "j", "--port", "25565", "--rcon-port", "25999"]), 2)

    def test_prepare_writes_random_password_locally(self):
        with tempfile.TemporaryDirectory() as t:
            jar = pathlib.Path(t, "s.jar"); jar.write_bytes(b"x")
            f1 = stage_server.prepare(pathlib.Path(t, "a"), jar, 25601, 25602)
            f2 = stage_server.prepare(pathlib.Path(t, "b"), jar, 25601, 25602)
            p1 = (f1 / "server.properties").read_text(); p2 = (f2 / "server.properties").read_text()
            self.assertNotEqual(p1, p2)
            self.assertIn("rcon.port=25602", p1)


if __name__ == "__main__":
    unittest.main()
