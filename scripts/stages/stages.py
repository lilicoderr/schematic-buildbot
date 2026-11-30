#!/usr/bin/env python3
"""Per-stage live tests for the Ender Dragon roadmap (disposable server only).

RCON password is read at runtime from the server.properties given on the command
line; it is never printed or stored. Ports 25565/25575 are refused.
"""
import argparse
import os
import json
import pathlib
import math
import re
import socket
import struct
import subprocess
import sys
import time

FORBIDDEN = {25565, 25575}
DEATH_RE = re.compile(r"\b(died|you died|death)\b|사망", re.I)
DONE_RE = re.compile(r"^\s*(done:|완료:)", re.I | re.M)
STUCK_RE = re.compile(r"^\s*(stuck:|막힘:|a person is needed|사람이 필요)", re.I | re.M)
STOP_RE = re.compile(r"^\s*(stopped \(|중단\()", re.I | re.M)


def parse_log(text, exit_code=None):
    """Classify a bot log: returns dict(done, died, stuck, stopped, passed)."""
    died = bool(DEATH_RE.search(text))
    done = bool(DONE_RE.search(text))
    stuck = bool(STUCK_RE.search(text))
    stopped = bool(STOP_RE.search(text))
    ok_exit = exit_code in (None, 0)
    return {"done": done, "died": died, "stuck": stuck, "stopped": stopped,
            "passed": done and ok_exit and not died and not stuck}


def streak_ok(passes, need=3):
    """True if `need` consecutive passes occurred; also returns best streak."""
    best = cur = 0
    for p in passes:
        cur = cur + 1 if p else 0
        best = max(best, cur)
    return best >= need, best


def parse_locate(reply):
    m = re.search(r"\[(-?\d+), (~|-?\d+), (-?\d+)\]", reply)
    return (int(m.group(1)), int(m.group(3))) if m else None


class Rcon:
    def __init__(self, props_path):
        props = dict(l.split("=", 1) for l in
                     pathlib.Path(props_path).read_text(encoding="utf-8").splitlines() if "=" in l)
        port = int(props["rcon.port"])
        if port in FORBIDDEN or int(props.get("server-port", 0)) in FORBIDDEN:
            raise SystemExit("refusing protected port 25565/25575")
        self.s = socket.create_connection(("127.0.0.1", port), timeout=15)
        self.s.settimeout(180)  # `locate` in an ungenerated Nether can take a while
        self._send(1, 3, props["rcon.password"])
        self._read()

    def _send(self, i, t, body):
        d = struct.pack("<ii", i, t) + body.encode() + b"\0\0"
        self.s.sendall(struct.pack("<i", len(d)) + d)

    def _exact(self, n):
        out = b""
        while len(out) < n:
            c = self.s.recv(n - len(out))
            if not c:
                raise OSError("rcon closed")
            out += c
        return out

    def _read(self):
        return self._exact(struct.unpack("<i", self._exact(4))[0])[8:-2].decode("utf-8", "replace")

    def cmd(self, c):
        self._send(2, 2, c)
        return self._read()


def count_item(r, p, item):
    m = re.search(r"(\d+)", r.cmd(f"clear {p} minecraft:{item} 0"))
    return int(m.group(1)) if m else 0


def carried_in_log(text, item):
    """`clear` needs the player online and the bot has left by the time the check runs: the bot's
    own final inventory line (`carried: {...}`) is the offline evidence."""
    m = re.search(r'"%s":\s*(\d+)' % re.escape(item), text[text.rfind("carried:"):] if "carried:" in text else "")
    return int(m.group(1)) if m else 0


def has_adv(r, p, adv):
    out = r.cmd(f"advancement test {p} {adv}").lower()
    return "has all" in out or "has the" in out and "does not" not in out


GEAR = ["diamond_sword", "diamond_pickaxe", "diamond_helmet", "diamond_chestplate",
        "diamond_leggings", "diamond_boots", "shield", "bow", "water_bucket", "lava_bucket",
        "flint_and_steel", "cooked_beef 32", "cobblestone 64", "oak_planks 64", "arrow 64"]


# What the bot's goal lists want before the stage hook runs (so the harness isolates the hook).
KIT = GEAR[:12] + ["cobblestone 64", "bucket 2", "iron_helmet", "iron_chestplate", "iron_sword", "golden_helmet",
                   "torch 16", "arrow 64", "oak_planks 64", "stick 16", "coal 16", "crafting_table",
                   "iron_ingot 8", "furnace", "obsidian 10"]


def give_kit(r, p):
    give(r, p, KIT)


def portal_lit(r, x, z, y=100):
    """Stage 2 ends with a lit portal beside the start (the bot is offline by then, so scan the
    forceloaded area; `clone ... filtered` only counts and copies into the sky)."""
    out = r.cmd(f"execute in minecraft:overworld run clone {x-20} {y-4} {z-20} {x+20} {y+8} {z+20} "
                f"{x-20} {y+60} {z-20} filtered minecraft:nether_portal")
    print("portal probe:", out, flush=True)
    m = re.search(r"(\d+)", out)
    return bool(m) and "cloned" in out.lower() and int(m.group(1)) >= 6


def give(r, p, items):
    for it in items:
        name, _, n = it.partition(" ")
        r.cmd(f"give {p} minecraft:{name} {n or 1}")


def reset(r, p, x, z, dim="overworld", y=100):
    r.cmd(f"gamemode creative {p}")  # the previous run may have left the bot among blazes
    r.cmd(f"gamerule keepInventory false")
    r.cmd("gamerule doImmediateRespawn true")
    r.cmd("difficulty normal")
    r.cmd("scoreboard objectives add deaths deathCount")
    r.cmd(f"scoreboard players set {p} deaths 0")
    r.cmd(f"clear {p}")
    r.cmd(f"effect clear {p}")
    r.cmd(f"advancement revoke {p} everything")
    r.cmd(f"gamemode survival {p}")
    r.cmd(f"execute in minecraft:{dim} run forceload add {x-32} {z-32} {x+32} {z+32}")
    r.cmd(f"execute in minecraft:{dim} run tp {p} {x} {y} {z}")
    r.cmd(f"effect give {p} minecraft:slow_falling 15 0 true")


# ---- stage setups: each takes (rcon, player, ctx) and leaves the player ready.
# Each check takes (rcon, player) and returns True when the stage goal is met in-world.

def platform(r, dim, x, y, z, half, block="stone"):
    r.cmd(f"execute in minecraft:{dim} run fill {x-half} {y-1} {z-half} {x+half} {y-1} {z+half} minecraft:{block}")
    r.cmd(f"execute in minecraft:{dim} run fill {x-half} {y} {z-half} {x+half} {y+8} {z+half} minecraft:air")


def setup0(r, p, c):
    reset(r, p, c["x"], c["z"], y=c.get("y", 100))
    platform(r, "overworld", c["x"], c.get("y", 100), c["z"], 6, "grass_block")


def setup1(r, p, c):
    setup0(r, p, c)
    give(r, p, GEAR[:2] + ["iron_helmet", "iron_chestplate", "iron_leggings", "iron_boots"])


def setup2(r, p, c):
    x, z, y = c["x"], c["z"], 100
    reset(r, p, x, z, y=y)
    platform(r, "overworld", x, y, z, 20)
    r.cmd(f"execute in minecraft:overworld run fill {x+3} {y-1} {z-2} {x+7} {y-1} {z+2} minecraft:lava")
    give_kit(r, p)


def setup3a(r, p, c):
    reset(r, p, c["x"], c["z"], y=100)  # replaced below by the fortress tp
    loc = parse_locate(r.cmd("execute in minecraft:the_nether run locate structure minecraft:fortress"))
    if not loc:
        raise RuntimeError("no fortress located")
    fx, fz = loc
    r.cmd(f"execute in minecraft:the_nether run forceload add {fx-32} {fz-32} {fx+48} {fz+64}")
    # blazes pile up between runs (the spawner keeps filling a forceloaded fortress): start each run from a fresh camp
    r.cmd("execute in minecraft:the_nether run kill @e[type=minecraft:blaze]")
    r.cmd("execute in minecraft:the_nether run kill @e[type=minecraft:small_fireball]")
    # the bot's earlier covers (cobblestone; the fortress has none) would block the next run's stand
    for y0 in range(36, 92, 8):
        r.cmd(f"execute in minecraft:the_nether run fill {fx-10} {y0} {fz-10} {fx+40} {y0+7} {fz+60} minecraft:air replace minecraft:cobblestone")
    r.cmd(f"execute in minecraft:the_nether run tp {p} {fx} 70 {fz}")
    r.cmd(f"effect give {p} minecraft:slow_falling 20 0 true")
    r.cmd(f"effect give {p} minecraft:fire_resistance 1500 0 true")
    give_kit(r, p)
    give(r, p, ["cobblestone 64"])  # no cobblestone to gather in the Nether
    r.cmd(f"effect give {p} minecraft:instant_health 1 10 true")
    r.cmd(f"effect give {p} minecraft:saturation 5 5 true")


ENDERMEN_3B = [(8, 0), (-9, 5), (4, -10)]  # 3 endermen (cap 6), all within 15 blocks of the pit


def pit_3b(r, x, z):
    """A real pit on grass at night: 1x2 footprint, 2 deep (cells y 98-99, ground surface y 99),
    solid walls around it, a stone roof over it, and one 1-wide 2-high side entrance at x-1."""
    ov = "execute in minecraft:overworld run "
    r.cmd(ov + f"fill {x-16} 94 {z-16} {x+16} 108 {z+16} minecraft:air")  # clear the old test area
    r.cmd(ov + f"fill {x-16} 94 {z-16} {x+16} 97 {z+16} minecraft:stone")  # solid base
    r.cmd(ov + f"fill {x-16} 98 {z-16} {x+16} 98 {z+16} minecraft:dirt")  # walls at 98
    r.cmd(ov + f"fill {x-16} 99 {z-16} {x+16} 99 {z+16} minecraft:grass_block")  # surface at 99
    r.cmd(ov + f"fill {x} 98 {z} {x+1} 99 {z} minecraft:air")  # the pit
    r.cmd(ov + f"fill {x} 100 {z} {x+1} 100 {z} minecraft:stone")  # roof over the pit
    r.cmd(ov + f"fill {x-1} 99 {z} {x-1} 100 {z} minecraft:air")  # side entrance, 1 wide, 2 high


def setup3b(r, p, c):
    """Overworld hunt at night: the bot starts inside the pit, with gear and food, and 3 endermen
    within 15 blocks. No gold: the Nether has no endermen, so the Nether variant only sent the bot wandering."""
    x, z = c["x"], c["z"]
    pit_3b(r, x, z)  # built first, so the bot is never put inside a wall
    reset(r, p, x, z, dim="overworld", y=98)  # feet in the pit (cell y 98)
    r.cmd("time set night")
    r.cmd("gamerule doWeatherCycle false")  # rain makes the bot refuse the hunt ("rain makes endermen teleport")
    r.cmd("weather clear 1000000")
    r.cmd("kill @e[type=minecraft:enderman]")
    r.cmd("kill @e[type=minecraft:item]")
    give_kit(r, p)
    give(r, p, ["cooked_beef 32"])
    # worn, not just carried: an unworn set makes the bot shelter ("armor 0") instead of fighting
    for slot, it in (("head", "diamond_helmet"), ("chest", "diamond_chestplate"), ("legs", "diamond_leggings"),
                     ("feet", "diamond_boots")):
        r.cmd(f"item replace entity {p} armor.{slot} with minecraft:{it}")
    summon_endermen_3b(r, x, z, 100)


def summon_endermen_3b(r, x, z, y):
    for dx, dz in ENDERMEN_3B:
        r.cmd(f"execute in minecraft:overworld run summon minecraft:enderman {x+dx} {y} {z+dz} {{PersistenceRequired:1b}}")


def late3b(r, p, c):
    """After the throwaway session, just before the real one: fresh endermen for the real session
    (the throwaway one may have fought some)."""
    x, z, y = c["x"], c["z"], 100
    r.cmd("kill @e[type=minecraft:enderman]")
    summon_endermen_3b(r, x, z, y)


def setup4(r, p, c):
    """14 eyes and a kit, dropped about 700 blocks east of the nearest stronghold; the bot has to
    triangulate, walk there, dig down and light the portal itself (the --seed gives it the rings)."""
    x, z = c["x"], c["z"]
    reset(r, p, x, z, y=100)
    loc = parse_locate(r.cmd("execute in minecraft:overworld run locate structure minecraft:stronghold"))
    if not loc:
        raise RuntimeError("no stronghold located")
    sx, sz = loc
    # about 700 blocks out, in the first direction that is dry land (an ocean start is a swim, not a test)
    for attempt in range(3):  # the heightmap of a chunk that is still generating reads as void
        for deg in (0, 45, 90, 135, 180, 225, 270, 315):
            gx = sx + round(700 * math.cos(math.radians(deg)))
            gz = sz + round(700 * math.sin(math.radians(deg)))
            r.cmd(f"execute in minecraft:overworld run forceload add {gx-16} {gz-16} {gx+16} {gz+16}")
            out = r.cmd(f"execute in minecraft:overworld positioned {gx} 0 {gz} positioned over world_surface "
                        f"if block ~ ~-1 ~ #minecraft:dirt run tp {p} ~ ~ ~")
            if "Teleported" in out:
                break
        else:
            time.sleep(5)
            continue
        break
    else:
        raise RuntimeError("no dry land 700 blocks from the stronghold")
    r.cmd("time set 1000")  # daytime: the walk is long
    give_kit(r, p)
    give(r, p, ["ender_eye 14", "water_bucket", "cooked_beef 32"])
    print("stage 4 stronghold near", sx, sz, "start", gx, gz, flush=True)


def setup5(r, p, c):
    reset(r, p, 100, 0, dim="the_end", y=50)
    give(r, p, GEAR[:6] + ["bow", "arrow 128", "cobblestone 128", "water_bucket", "cooked_beef 32", "shield"])


def check_dragon(r, p):
    if has_adv(r, p, "minecraft:end/kill_dragon"):
        return True
    out = r.cmd("execute in minecraft:the_end if entity @e[type=minecraft:ender_dragon]")
    return "Test failed" in out  # no dragon left


STAGES = {
    "0": dict(setup=setup0, goal="stage0", minutes=20, check=lambda r, p: True),
    "1": dict(setup=setup1, goal="gear", minutes=20, check=lambda r, p: count_item(r, p, "diamond_pickaxe") > 0),
    "2": dict(setup=setup2, goal="nether-portal", minutes=15,
              check=lambda r, p: portal_lit(r, 6000, 6000)),
    "3a": dict(setup=setup3a, goal="blaze-rods", minutes=30, check=lambda r, p: count_item(r, p, "blaze_rod") >= 7,
               log_check=lambda t: carried_in_log(t, "blaze_rod") >= 7),
    "3b": dict(setup=setup3b, late=late3b, goal="ender-pearls", minutes=20, check=lambda r, p: count_item(r, p, "ender_pearl") >= 12,
               log_check=lambda t: carried_in_log(t, "ender_pearl") >= 12),
    "4": dict(setup=setup4, goal="enter-end", minutes=40, check=lambda r, p: has_adv(r, p, "minecraft:story/enter_the_end")),
    "5": dict(setup=setup5, goal="kill-dragon", minutes=30, check=check_dragon),
    "6": dict(setup=setup0, goal="ender-dragon", minutes=120, check=check_dragon),
}


def wait_online(rc, player, secs=240):
    """Poll RCON `list` until the bot is on the server (setup needs it online)."""
    end = time.time() + secs
    while time.time() < end:
        if player in rc.cmd("list"):
            time.sleep(2)
            return True
        time.sleep(1)
    return False


HOSTILE = ["piglin", "piglin_brute", "zombified_piglin", "hoglin", "blaze", "wither_skeleton", "ghast",
           "magma_cube", "zombie", "skeleton", "creeper", "enderman", "item"]


def cleanup(rc):
    """The bot rejoins where the last run left it: clear what would kill it before it can be set up."""
    for h in HOSTILE:
        rc.cmd(f"kill @e[type=minecraft:{h}]")


def run_bot(a, goal, minutes, log_path, rc=None, after_join=None, late=None):
    """The bot plans from its inventory at join and never re-reads it, so setup is done in a
    throwaway first session (player data is saved on disconnect); the real run is session two."""
    os.makedirs(a.out, exist_ok=True)
    for f in pathlib.Path(a.out).glob("survival-*.state"):  # a stale state would leak between runs
        f.unlink()
    cmd = [os.path.abspath(a.bot), "survival", "--goal", goal, f"127.0.0.1:{a.port}", "--name", a.player,
           "--minutes", str(minutes), "--allow-gather-anywhere"] + a.bot_arg
    real_cmd = list(cmd)
    if after_join:
        cleanup(rc)
        # the throwaway session must not act on the kit (the goal's dragon-run hook would throw the eyes)
        cmd = [("iron" if cmd[i - 1] == "--goal" else c) for i, c in enumerate(cmd)] if "--goal" in cmd else cmd
        warm_log = open(os.path.join(a.out, "warm.log"), "w", encoding="utf-8")
        warm = subprocess.Popen(cmd, stdout=warm_log, stderr=subprocess.STDOUT, cwd=a.out)
        try:
            if not wait_online(rc, a.player):
                raise RuntimeError("bot never joined")
            after_join()
            time.sleep(2)
            if "No entity" in rc.cmd(f"data get entity {a.player} Pos"):
                raise RuntimeError("bot left or died during setup")
        finally:
            warm.kill()
            warm.wait()
        for _ in range(60):
            if a.player not in rc.cmd("list"):
                break
            time.sleep(1)
        for f in pathlib.Path(a.out).glob("survival-*.state"):  # the throwaway goal's resume file
            f.unlink()
        if late:
            late()
        cleanup(rc) if not late else None  # blazes alive at join are never announced to the bot: let them respawn live
        time.sleep(3)
    cmd = real_cmd
    with open(log_path, "w", encoding="utf-8") as lf:
        p = subprocess.Popen(cmd, stdout=lf, stderr=subprocess.STDOUT, cwd=a.out)
        try:
            p.wait(timeout=minutes * 60 + 60)
            return p.returncode, False
        except subprocess.TimeoutExpired:
            p.kill()
            return None, True


def run_stage(a, rc, name, spec):
    ctx = {"x": a.origin_x, "z": a.origin_z}
    out = pathlib.Path(a.out)
    runs, passes = [], []
    for i in range(1, a.repeat + 1):
        log = out / f"stage{name}_run{i}.log"
        t0 = time.time()
        try:
            code, timed_out = run_bot(a, a.goal or spec["goal"], a.minutes or spec["minutes"], log, rc,
                                      lambda: spec["setup"](rc, a.player, ctx),
                                      (lambda: spec["late"](rc, a.player, ctx)) if spec.get("late") else None)
            text = log.read_text(encoding="utf-8", errors="replace")
            info = parse_log(text, code)
            m = re.search(r"(\d+)", rc.cmd(f"scoreboard players get {a.player} deaths"))
            deaths = int(m.group(1)) if m else 0
            in_world = bool(spec["check"](rc, a.player)) or bool(spec.get("log_check") and spec["log_check"](text))
            ok = info["passed"] and not timed_out and deaths == 0 and in_world
            err = None
        except Exception as e:  # setup/RCON failure counts as a failed run
            info, code, timed_out, deaths, ok, err = {}, None, False, 0, False, str(e)
        passes.append(ok)
        runs.append({"run": i, "pass": ok, "exit": code, "timeout": timed_out, "deaths": deaths,
                     "log": str(log), "secs": round(time.time() - t0), "error": err, **info})
        print(f"stage {name} run {i}/{a.repeat}: {'PASS' if ok else 'FAIL'}", flush=True)
        if a.stop_on_streak and streak_ok(passes)[0]:
            break
    good, best = streak_ok(passes)
    return {"stage": name, "goal": a.goal or spec["goal"], "runs": runs,
            "best_streak": best, "stage_passed": good}


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--stage", required=True, help="0,1,2,3a,3b,4,5,6 or comma list or 'all'")
    ap.add_argument("--props", required=True, help="path to the disposable server's server.properties")
    ap.add_argument("--port", type=int, required=True, help="game port of that server")
    ap.add_argument("--bot", required=True, help="path to build-bot executable")
    ap.add_argument("--bot-arg", action="append", default=[], help="extra bot CLI arg (repeatable)")
    ap.add_argument("--player", default="StageBot")
    ap.add_argument("--goal", help="override the bot --goal value")
    ap.add_argument("--minutes", type=int, help="override per-run timeout")
    ap.add_argument("--repeat", type=int, default=3)
    ap.add_argument("--stop-on-streak", action="store_true", help="stop once 3 passes in a row")
    ap.add_argument("--origin-x", dest="origin_x", type=int, default=6000)
    ap.add_argument("--origin-z", dest="origin_z", type=int, default=6000)
    ap.add_argument("--out", default="stage-results")
    a = ap.parse_args(argv)
    if a.port in FORBIDDEN:
        print("refusing protected port", a.port, file=sys.stderr)
        return 2
    names = list(STAGES) if a.stage == "all" else a.stage.split(",")
    bad = [n for n in names if n not in STAGES]
    if bad:
        print("unknown stage:", bad, file=sys.stderr)
        return 2
    pathlib.Path(a.out).mkdir(parents=True, exist_ok=True)
    rc = Rcon(a.props)
    if "--seed" not in a.bot_arg:  # the bot locates fortresses/strongholds from a seed the user gives
        m = re.search(r"\[(-?\d+)\]", rc.cmd("seed"))
        if m:
            a.bot_arg += ["--seed", m.group(1)]
    results = [run_stage(a, rc, n, STAGES[n]) for n in names]
    pathlib.Path(a.out, "results.json").write_text(json.dumps(results, indent=2, ensure_ascii=False), encoding="utf-8")
    return 0 if all(r["stage_passed"] for r in results) else 1


if __name__ == "__main__":
    sys.exit(main())
