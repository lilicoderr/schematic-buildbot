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
