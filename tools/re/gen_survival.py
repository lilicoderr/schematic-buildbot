#!/usr/bin/env python3
"""Compact survival facts (recipes, tags, block drops, hardness, fuels) for the resource planner.

    python -I gen_survival.py --data <data/minecraft of the vanilla datapack>
        --items <reports/items.json> --hardness <output of DumpHardness.java> --out v767.txt

Only registry names and numbers are written; no Mojang code or files are copied into the repo.
"""
import argparse, glob, json, os, sys

sys.path.append(os.path.dirname(os.path.abspath(__file__)))
import survival_loot  # noqa: E402

# Burn times in ticks, transcribed as facts from the furnace fuel table. "#x" = item tag x.
FUELS = """lava_bucket 20000,coal_block 16000,blaze_rod 2400,coal 1600,charcoal 1600,dried_kelp_block 4001
#boats 1200,#hanging_signs 800,#logs 300,#bamboo_blocks 300,#planks 300,bamboo_mosaic 300,#wooden_stairs 300
#wooden_slabs 150,#wooden_trapdoors 300,#wooden_pressure_plates 300,#wooden_fences 300,#fence_gates 300
#signs 200,#wooden_doors 200,wooden_pickaxe 200,wooden_axe 200,wooden_shovel 200,wooden_sword 200,wooden_hoe 200
#wool 100,#wooden_buttons 100,stick 100,#saplings 100,bowl 100,#wool_carpets 67,bamboo 50,scaffolding 50
crafting_table 300,chest 300,ladder 300,bookshelf 300"""

TOOL_KINDS = ("pickaxe", "axe", "shovel", "hoe")


def short(s):
    return s.split(":", 1)[-1]


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def read_tag(root, kind, name, seen=()):
    out = []
    for v in load(os.path.join(root, "tags", kind, name + ".json"))["values"]:
        v = v["id"] if isinstance(v, dict) else v
        if v.startswith("#"):
            sub = short(v[1:])
            if sub not in seen:
                out += read_tag(root, kind, sub, seen + (name,))
        else:
            out.append(short(v))
    return list(dict.fromkeys(out))


def ingredient(spec, tags):
    """'name', '#tag' or 'a|b'."""
    if isinstance(spec, list):
        return "|".join(ingredient(s, tags) for s in spec)
    if "tag" in spec:
        tags.add(short(spec["tag"]))
        return "#" + short(spec["tag"])
    return short(spec["item"])


def recipes(root, tags):
    lines = []
    for path in sorted(glob.glob(os.path.join(root, "recipe", "*.json"))):
        r = load(path)
        kind = short(r["type"])
        if kind in ("crafting_shaped", "crafting_shapeless"):
            need = {}
            grid = ""
            if kind == "crafting_shaped":
                rows = r["pattern"]
                for ch in "".join(rows):
                    if ch != " ":
                        k = ingredient(r["key"][ch], tags)
                        need[k] = need.get(k, 0) + 1
                index = {k: str(i) for i, k in enumerate(need)}
                grid = " =" + "/".join(
                    "".join("." if ch == " " else index[ingredient(r["key"][ch], tags)] for ch in row) for row in rows)
                size = 2 if len(rows) <= 2 and max(map(len, rows)) <= 2 else 3
            else:
                for i in r["ingredients"]:
                    k = ingredient(i, tags)
                    need[k] = need.get(k, 0) + 1
                size = 2 if len(r["ingredients"]) <= 4 else 3
            ings = " ".join(f"{k}*{n}" for k, n in need.items())
            lines.append(f"C {short(r['result']['id'])} {r['result'].get('count', 1)} {size} {ings}{grid}")
        elif kind == "smelting":
            lines.append(f"S {short(r['result']['id'])} {ingredient(r['ingredient'], tags)} {r.get('cookingtime', 200)}")
        elif kind == "smithing_transform":
            parts = " ".join(ingredient(r[k], tags) for k in ("template", "base", "addition"))
            lines.append(f"M {short(r['result']['id'])} {parts}")
    return sorted(set(lines))


def block_lines(root, hardness):
    mineable = {k: set(read_tag(root, "block", "mineable/" + k)) for k in TOOL_KINDS}
    needs = [(t, set(read_tag(root, "block", f"needs_{n}_tool"))) for t, n in ((1, "stone"), (2, "iron"), (3, "diamond"))]
    lines = []
    for line in open(hardness, encoding="utf-8"):
        name, hard, req = line.split()
        kinds = ",".join(k for k in TOOL_KINDS if name in mineable[k]) or "-"
        tier = max([t for t, s in needs if name in s], default=0)
        table = os.path.join(root, "loot_table", "blocks", name + ".json")
        drops = survival_loot.drops(load(table)) if os.path.exists(table) else []
        lines.append(" ".join(["B", name, f"{float(hard):g}", req, kinds, str(tier)] + drops))
    return lines


def main():
    ap = argparse.ArgumentParser()
    for a in ("--data", "--items", "--hardness", "--out"):
        ap.add_argument(a, required=True)
    args = ap.parse_args()
    tags = set()
    rec = recipes(args.data, tags)
    fuel_lines = []
    never = set(read_tag(args.data, "item", "non_flammable_wood"))
    done = set()
    for pair in FUELS.replace("\n", ",").split(","):
        name, ticks = pair.split()
        names = read_tag(args.data, "item", name[1:]) if name[0] == "#" else [name]
        for n in names:
            if n not in never and n not in done:
                done.add(n)
                fuel_lines.append(f"F {n} {ticks}")
    tag_lines = [f"G {t} " + " ".join(read_tag(args.data, "item", t)) for t in sorted(tags)]
    items = []
    for key, v in sorted(load(args.items).items()):
        c = v["components"]
        stack, dur = c.get("minecraft:max_stack_size", 64), c.get("minecraft:max_damage", 0)
        items.append(f"I {short(key)} {stack} {dur}")
    head = ["# GENERATED by tools/re/gen_survival.py from the official 1.21.1 server: vanilla datapack",
            "# (recipes, tags, block loot tables), items report, block hardness. Names and numbers only."]
    out = head + tag_lines + rec + fuel_lines + items + block_lines(args.data, args.hardness)
    with open(args.out, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
