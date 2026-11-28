#!/usr/bin/env python3
"""Compare mc-seed predictions with a vanilla 1.21.1 server over RCON `locate`.

Run it against a throwaway server you started yourself (never one with players: `locate` is
CPU heavy). Build the helper first: cargo build -p mc-seed --example probe

    python tools/verify_seed.py --probe target/debug/examples/probe --port 25576 --password pw -o truth.json

Standard library only. The world seed is read with the `seed` command.
"""
import argparse
import json
import math
import os
import random
import re
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from verify_rcon import Rcon  # noqa: E402

AT = re.compile(r"is at \[(-?\d+), (~|-?\d+), (-?\d+)\]")
STRUCTURES = {  # our name: (dimension, vanilla locate argument, origin spread)
    "village": ("overworld", "#minecraft:village", 6000),
    "ruined_portal": ("overworld", "#minecraft:ruined_portal", 6000),
    "stronghold": ("overworld", "minecraft:stronghold", 6000),
    "fortress": ("the_nether", "minecraft:fortress", 1500),
    "bastion": ("the_nether", "minecraft:bastion_remnant", 1500),
    "nether_ruined_portal": ("the_nether", "minecraft:ruined_portal_nether", 1500),
}
BIOMES = {"overworld": ["forest", "plains", "desert", "taiga", "jungle", "swamp", "dark_forest", "birch_forest"],
          "the_nether": ["nether_wastes", "warped_forest", "crimson_forest", "soul_sand_valley"]}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--probe", required=True)
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=25576)
    ap.add_argument("--password", required=True)
    ap.add_argument("--origins", type=int, default=6)
    ap.add_argument("--pause", type=float, default=0.5, help="seconds between locate commands")
    ap.add_argument("-o", "--out")
    a = ap.parse_args()
    rcon = Rcon(a.host, a.port, a.password)
    seed = int(re.search(r"\[(-?\d+)\]", rcon.run("seed")).group(1))
    rng = random.Random(seed & 0xFFFFFFFF)
    probe = subprocess.Popen([a.probe], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def ask(*words):
        probe.stdin.write(" ".join(map(str, words)) + "\n")
        probe.stdin.flush()
        return probe.stdout.readline().strip()

    def locate(dim, kind, target, x, z):
        time.sleep(a.pause)
        reply = rcon.run(f"execute in minecraft:{dim} positioned {x} 64 {z} run locate {kind} {target}")
        m = AT.search(reply)
        if not m:
            return None
        return int(m.group(1)), None if m.group(2) == "~" else int(m.group(2)), int(m.group(3))

    rows = []
    for name, (dim, target, spread) in STRUCTURES.items():
        for _ in range(a.origins):
            x, z = rng.randint(-spread, spread), rng.randint(-spread, spread)
            truth = locate(dim, "structure", target, x, z)
            if truth is None:
                continue
            ours = [tuple(map(int, p.split(","))) for p in ask(name, seed, x, z, 40).split()]
            # recall: is vanilla's answer among our predictions, at the exact position?
            rows.append({"test": "recall", "kind": name, "origin": [x, z], "truth": [truth[0], truth[2]],
                         "ok": (truth[0], truth[2]) in ours,
                         "nearest_same": bool(ours) and ours[0] == (truth[0], truth[2])})
            # precision: standing on our nearest prediction, does vanilla report that very spot?
            if ours:
                px, pz = ours[0]
                back = locate(dim, "structure", target, px, pz)
                rows.append({"test": "precision", "kind": name, "origin": [x, z], "predicted": [px, pz],
                             "truth": back and [back[0], back[2]], "ok": bool(back) and (back[0], back[2]) == (px, pz)})
    for dim, names in BIOMES.items():
        d = "nether" if dim == "the_nether" else "overworld"
        for i, biome in enumerate(names):
            x, z = rng.randint(-3000, 3000), rng.randint(-3000, 3000)
            truth = locate(dim, "biome", "minecraft:" + biome, x, z)
            ours = ask("biome", seed, d, x, z, biome)
            if truth is None:
                continue
            tx, ty, tz = truth
            at_truth = ask("at", seed, d, tx, ty, tz)
            row = {"test": "biome", "kind": biome, "dim": d, "origin": [x, z], "truth": [tx, ty, tz],
                   "ok": at_truth == biome, "ours": None, "gap": None}
            if ours != "none":
                ox, oz = map(int, ours.split())
                row["ours"] = [ox, oz]
                row["gap"] = round(math.hypot(ox - x, oz - z) - math.hypot(tx - x, tz - z))
            rows.append(row)
            # precision: standing on OUR hit, vanilla must find that biome right there
            if ours != "none":
                back = locate(dim, "biome", "minecraft:" + biome, ox, oz)
                rows.append({"test": "biome_precision", "kind": biome, "dim": d, "predicted": [ox, oz],
                             "truth": back and list(back), "ok": bool(back) and (back[0], back[2]) == (ox, oz)})
    probe.stdin.close()
    for test in ("recall", "precision", "biome", "biome_precision"):
        sel = [r for r in rows if r["test"] == test]
        print(f"seed {seed} {test}: {sum(r['ok'] for r in sel)}/{len(sel)}")
    for r in rows:
        if not r["ok"] or (r["test"] == "biome" and (r["gap"] is None or abs(r["gap"]) > 64)):
            print("  check:", json.dumps(r))
    if a.out:
        with open(a.out, "w", encoding="utf-8") as f:
            json.dump({"seed": seed, "rows": rows}, f)


if __name__ == "__main__":
    main()
