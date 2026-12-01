#!/usr/bin/env python3
"""Live night-shelter check: hut on grass, hut under trees, hut on stone, underground stair.

Disposable server only (ports 25565/25575 are refused). Test scaffolding over RCON, not a
ladder or stage run: the site is built with `fill`, the bot is teleported onto it and given
32 dirt and a wooden pickaxe, the day cycle is frozen at dusk, and zombies are summoned to try
the shelter. At the end time is set to day to see whether the bot gets out.
The RCON password is read from server.properties and never printed.

    python shelter_live.py --props D:\\tmp\\shelter\\server.properties --bot build-bot.exe \\
        --port 25572 --out D:\\tmp\\shelter-out --trials 5 [--only hut-on-grass,...]
"""
import argparse
import json
import os
import pathlib
import re
import subprocess
import sys
import time

from stages import Rcon

NAME = "ShelterBot"
# scenario: (SURVIVAL_FORCE_HUT set, floor block, trees over the site)
SCENARIOS = {
    "hut-on-grass": (True, "grass_block", False),
    "hut-under-trees": (True, "grass_block", True),
    "hut-on-stone": (True, "stone", False),
    "underground-stair": (False, "grass_block", False),
    "stair-on-stone": (False, "stone", False),
    "stair-under-trees": (False, "grass_block", True),
}
FLOOR_Y = 70  # the floor block; the bot stands on it at FLOOR_Y + 1
# half-size of the built site. The bot walks off it before dusk (it gathers wood): at 9 it reached
# the natural caves beside the stone site (live stair-on-stone trial 1), which are not the test's
SITE_R = 12
OFFSETS_ORTH = [(1, 0), (-1, 0), (0, 1), (0, -1)]
OFFSETS_DIAG = [(1, 1), (1, -1), (-1, 1), (-1, -1)]


def site_origin(i):
    return 300 + 60 * i, 300


def build_site(r, scenario, x, z):
    floor, trees = SCENARIOS[scenario][1], SCENARIOS[scenario][2]
    r.cmd(f"forceload add {x - 16} {z - 16} {x + 16} {z + 16}")
    r.cmd(f"execute in minecraft:overworld run kill @e[type=!minecraft:player,x={x},y={FLOOR_Y},z={z},distance=..40]")
    r.cmd(f"fill {x - SITE_R} 60 {z - SITE_R} {x + SITE_R} {FLOOR_Y - 1} {z + SITE_R} stone")
    r.cmd(f"fill {x - SITE_R} {FLOOR_Y} {z - SITE_R} {x + SITE_R} {FLOOR_Y} {z + SITE_R} {floor}")
    r.cmd(f"fill {x - SITE_R} {FLOOR_Y + 1} {z - SITE_R} {x + SITE_R} {FLOOR_Y + 30} {z + SITE_R} air")  # natural ground above the floor would catch the bot
    if trees:
        r.cmd(f"fill {x + 4} {FLOOR_Y + 1} {z + 4} {x + 4} {FLOOR_Y + 5} {z + 4} oak_log")
        r.cmd(f"fill {x - 3} {FLOOR_Y + 3} {z - 3} {x + 3} {FLOOR_Y + 5} {z + 3} oak_leaves[persistent=true]")


def bot_pos(r):
    m = re.search(r"\[([-\d.]+)d, ([-\d.]+)d, ([-\d.]+)d\]", r.cmd(f"data get entity {NAME} Pos"))
    return tuple(float(v) for v in m.groups()) if m else None


def bot_health(r):
    m = re.search(r"([-\d.]+)f", r.cmd(f"data get entity {NAME} Health"))
    return float(m.group(1)) if m else None


def cell_of(pos):
    return tuple(int(v // 1) for v in pos)


def is_open(r, c):
    """Open = replaceable (air, grass, flowers, water): a zombie or the bot's head can be there."""
    return "Test passed" in r.cmd(f"execute if block {c[0]} {c[1]} {c[2]} #minecraft:replaceable")


def shell_report(r, cell):
    """The cells around and above the bot at its cell: orthogonal sides at feet and head, the cell
    over the head and its orthogonal neighbours (roof), then the diagonal ones."""
    x, y, z = cell
    orth = [(x + dx, y + dy, z + dz) for dx, dz in OFFSETS_ORTH for dy in (0, 1)] + [(x, y + 2, z)]
    orth += [(x + dx, y + 2, z + dz) for dx, dz in OFFSETS_ORTH]
    diag = [(x + dx, y + dy, z + dz) for dx, dz in OFFSETS_DIAG for dy in (0, 1)] + [(x + dx, y + 2, z + dz) for dx, dz in OFFSETS_DIAG]
    open_orth = [c for c in orth if is_open(r, c)]
    open_diag = [c for c in diag if is_open(r, c)]
    return {"orth_cells": len(orth), "open_orth": [list(c) for c in open_orth],
            "diag_cells": len(diag), "open_diag": [list(c) for c in open_diag]}


def zombies_near(r, cell):
    """Shtest mobs standing in the bot's 3x3 neighbourhood at its own level or inside the shell
    (feet cells y..y+2). A mob standing on the roof (feet cell y+3) cannot reach the bot through
    a closed roof: it is listed as `roof` by the caller, not as a reach. Returns (inside, roof)
    lists of feet positions. The selector box is the 3x3x3 volume, which also catches roof-level
    mobs through its top face, so the cells are filtered here."""
    x, y, z = cell
    reply = r.cmd(f"execute as @e[tag=shtest,x={x - 1},y={y},z={z - 1},dx=3,dy=3,dz=3] run data get entity @s Pos")
    inside, roof = [], []
    for m in re.finditer(r"\[([-\d.]+)d, ([-\d.]+)d, ([-\d.]+)d\]", reply):
        px, py, pz = (float(v) for v in m.groups())
        c = cell_of((px, py, pz))
        if abs(c[0] - x) <= 1 and abs(c[2] - z) <= 1:
            (inside if c[1] <= y + 2 else roof).append((px, py, pz))
    return inside, roof


def summon_zombies(r, x, z):
    for dx, dz in [(6, 0), (-6, 0), (0, 6), (0, -6)]:
        r.cmd(f"summon minecraft:zombie {x + dx + 0.5} {FLOOR_Y + 1} {z + dz + 0.5} {{Tags:[\"shtest\"],PersistenceRequired:1b}}")


def wait_for(path, needle, secs):
    end = time.time() + secs
    while time.time() < end:
        if path.exists() and needle in path.read_text(encoding="utf-8", errors="replace"):
            return True
        time.sleep(2)
    return False


def launch(a, env, log, minutes):
    cmd = [os.path.abspath(a.bot), "survival", "--goal", "iron", f"127.0.0.1:{a.port}", "--name", NAME,
           "--minutes", str(minutes), "--allow-gather-anywhere"]
    lf = open(log, "w", encoding="utf-8")
    p = subprocess.Popen(cmd, stdout=lf, stderr=subprocess.STDOUT, cwd=str(pathlib.Path(a.out)), env=env)
    return p, lf


def stop(p, lf, r):
    p.kill()
    p.wait()
    lf.close()
    end = time.time() + 30
    while NAME in r.cmd("list") and time.time() < end:
        time.sleep(1)


def joined(r, secs):
    end = time.time() + secs
    while time.time() < end:
        if NAME in r.cmd("list"):
            return True
        time.sleep(1)
    return False


def run_trial(a, r, scenario, trial):
    force, _, _ = SCENARIOS[scenario]
    x, z = site_origin(list(SCENARIOS).index(scenario))
    out = pathlib.Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    rec = {"scenario": scenario, "trial": trial, "pass": False, "why": []}
    r.cmd("kill @e[tag=shtest]")
    r.cmd("gamerule doDaylightCycle true")  # a frozen clock is sent negative: the bot reads no night
    r.cmd("gamerule doMobSpawning false")
    build_site(r, scenario, x, z)
    # a fresh bot: no player data, so it joins at the world spawn, which is put on the site
    for f in (pathlib.Path(a.props).parent / "world" / "playerdata").glob("*.dat"):
        f.unlink()
    # a new player joins at the world spawn: the spawn is put on the site, with no spawn radius
    r.cmd("gamerule spawnRadius 0")
    r.cmd(f"setworldspawn {x} {FLOOR_Y + 1} {z}")
    env = dict(os.environ)
    env.pop("SURVIVAL_FORCE_HUT", None)
    for f in out.glob("survival-*.state"):
        f.unlink()
    # session one (setup only): the bot plans from its inventory at join, so the kit is given
    # right after join and the bot is saved on the site before the real session
    r.cmd("time set 1000")  # day: no shelter step before the bot is on the site
    p, lf = launch(a, env, out / f"{scenario}_{trial}.warm.log", 3)
    try:
        if not joined(r, 120):
            rec["why"].append("bot never joined")
            return rec
        time.sleep(2)
        r.cmd(f"execute in minecraft:overworld run tp {NAME} {x + 0.5} {FLOOR_Y + 1} {z + 0.5}")
        time.sleep(3)
        r.cmd(f"gamemode survival {NAME}")
        r.cmd(f"clear {NAME}")
        r.cmd(f"effect clear {NAME}")
        r.cmd(f"give {NAME} minecraft:dirt 32")
        r.cmd(f"give {NAME} minecraft:wooden_pickaxe 1")
        time.sleep(1)
    finally:
        stop(p, lf, r)
    for f in out.glob("survival-*.state"):
        f.unlink()
    # the real session
    r.cmd("gamerule doMobSpawning true")
    r.cmd("time set 1000")
    if force:
        env["SURVIVAL_FORCE_HUT"] = "1"
    log = out / f"{scenario}_{trial}.log"
    p, lf = launch(a, env, log, 12)
    try:
        if not joined(r, 120):
            rec["why"].append("bot never rejoined")
            return rec
        time.sleep(2)
        r.cmd(f"execute in minecraft:overworld run tp {NAME} {x + 0.5} {FLOOR_Y + 1} {z + 0.5}")
        time.sleep(1)
        on = bot_pos(r)
        rec["join_pos"] = list(on) if on else None
        if on is None or abs(on[0] - (x + 0.5)) > 7 or abs(on[2] - (z + 0.5)) > 7:
            rec["why"].append(f"bot not on the site: {on}")
            return rec
        r.cmd("time set 13000")
        if not wait_for(log, "sheltering until dawn", 150):
            rec["why"].append("no 'sheltering until dawn' line")
            return rec
        time.sleep(60)  # the shelter is built from the bot's own steps
        pos = bot_pos(r)
        if pos is None:
            rec["why"].append("bot gone after the shelter")
            return rec
        cell = cell_of(pos)
        rec["cell"] = list(cell)
        rec["shell"] = shell_report(r, cell)
        hp0 = bot_health(r)
        summon_zombies(r, x, z)
        reach = False
        seen, roof_seen = [], []
        for _ in range(20):
            time.sleep(2)
            inside, roof = zombies_near(r, cell)
            if inside:
                reach = True
                seen.append([list(v) for v in inside])
            if roof:
                roof_seen.append([list(v) for v in roof])
        rec["zombies_inside"] = seen[:5]
        rec["zombies_on_roof_polls"] = len(roof_seen)
        hp1 = bot_health(r)
        rec["health"] = [hp0, hp1]
        rec["zombie_reached"] = reach
        if hp1 is None:
            rec["why"].append("bot dead or gone during the zombie wait")
            return rec
        r.cmd("kill @e[tag=shtest]")
        r.cmd("time set 1000")
        dawn = wait_for(log, "dawn: back to work", 150)
        rec["dawn_line"] = dawn
        time.sleep(10)
        after = bot_pos(r)
        rec["left"] = bool(dawn and after and cell_of(after) != cell)
        problems = []
        if rec["shell"]["open_orth"]:
            problems.append("open side or roof cell")
        if rec["shell"]["open_diag"]:
            problems.append("open diagonal cell")
        if reach:
            problems.append("zombie reached the bot")
        if hp0 is not None and hp1 is not None and hp1 < hp0:
            problems.append("health dropped")
        if not rec["left"]:
            problems.append("did not leave at day")
        rec["why"] += problems
        rec["pass"] = not problems
        return rec
    finally:
        stop(p, lf, r)
        r.cmd("kill @e[tag=shtest]")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--props", required=True)
    ap.add_argument("--bot", required=True)
    ap.add_argument("--port", type=int, required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--trials", type=int, default=5)
    ap.add_argument("--first", type=int, default=1, help="number of the first trial in this run")
    ap.add_argument("--tag", default="run", help="results file: shelter-results-<tag>.json")
    ap.add_argument("--only", default="")
    a = ap.parse_args(argv)
    names = [s for s in a.only.split(",") if s] or list(SCENARIOS)
    results = []
    r = Rcon(a.props)
    for name in names:
        for t in range(a.first, a.first + a.trials):
            rec = run_trial(a, r, name, t)
            results.append(rec)
            verdict = "PASS" if rec["pass"] else "FAIL " + "; ".join(rec["why"])
            print(f"{name} trial {t}: {verdict}", flush=True)
            (pathlib.Path(a.out) / f"shelter-results-{a.tag}.json").write_text(json.dumps(results, indent=1), encoding="utf-8")
    for name in names:
        rs = [x for x in results if x["scenario"] == name]
        print(f"{name}: {sum(x['pass'] for x in rs)}/{len(rs)} pass", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
