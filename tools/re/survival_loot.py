"""Reduce a block loot table to expected drops with no Fortune, for three tools.

Output tokens: `N:item:expected` (bare or proper tool), `H:item:expected` (shears, only when
different), `T:item:expected` (Silk Touch, only when different).
"""

COUNTED = ("pickles", "eggs", "candles", "flower_amount", "layers")


def short(s):
    return s.split(":", 1)[-1]


def chance(cond, tool, mature):
    """Probability (0..1) that a condition holds for a naturally grown block."""
    kind = short(cond["condition"])
    if kind == "any_of":
        return max((chance(c, tool, mature) for c in cond["terms"]), default=0)
    if kind == "all_of":
        p = 1.0
        for c in cond["terms"]:
            p *= chance(c, tool, mature)
        return p
    if kind == "inverted":
        return 1 - chance(cond["term"], tool, mature)
    if kind == "match_tool":
        pred = cond.get("predicate", {})
        if "silk_touch" in str(pred):
            return 1.0 if tool == "T" else 0.0
        return 1.0 if tool == "H" and "shears" in str(pred.get("items", "")) else 0.0
    if kind == "table_bonus":
        return cond["chances"][0]
    if kind == "random_chance":
        return cond["chance"] if isinstance(cond["chance"], float) else 0.5
    if kind == "block_state_property":
        for key, value in cond.get("properties", {}).items():
            want = {"age": mature, "half": "lower", "part": "head", "type": "bottom"}.get(key)
            if key in COUNTED:
                want = "1"
            if want is not None and value != want:
                return 0.0
        return 1.0
    return 0.0 if kind == "damage_source_properties" else 1.0


def all_chance(conds, tool, mature):
    p = 1.0
    for c in conds or []:
        p *= chance(c, tool, mature)
    return p


def number(v):
    if not isinstance(v, dict):
        return float(v)
    if "min" in v:
        return (number(v["min"]) + number(v["max"])) / 2
    if "n" in v:
        return number(v["n"]) * number(v["p"])
    return float(v.get("value", 1))


def count_of(functions, tool, mature):
    n = 1.0
    for f in functions or []:
        if all_chance(f.get("conditions"), tool, mature) < 1:
            continue
        kind = short(f["function"])
        if kind == "set_count":
            n = (n if f.get("add") else 0) + number(f["count"])
        elif kind == "apply_bonus" and short(f["formula"]) == "binomial_with_bonus_count":
            n += f["parameters"]["extra"] * f["parameters"]["probability"]
    return n


def entry(e, tool, mature, p, out):
    """Add the entry's drops to `out`; returns the probability that the entry produced something."""
    p_here = p * all_chance(e.get("conditions"), tool, mature)
    if p_here <= 0:
        return 0.0
    kind = short(e["type"])
    if kind == "item":
        name = short(e["name"])
        out[name] = out.get(name, 0) + p_here * count_of(e.get("functions"), tool, mature)
    elif kind == "alternatives":
        left = p_here
        for child in e["children"]:
            left -= entry(child, tool, mature, left, out)
            if left <= 1e-9:
                break
        return p_here - max(left, 0)
    elif kind in ("group", "sequence"):
        for child in e["children"]:
            entry(child, tool, mature, p_here, out)
    return p_here


def evaluate(table, tool):
    ages = []

    def walk(x):
        if isinstance(x, dict):
            if "age" in x.get("properties", {}) and isinstance(x["properties"]["age"], str):
                ages.append(int(x["properties"]["age"]))
            for v in x.values():
                walk(v)
        elif isinstance(x, list):
            for v in x:
                walk(v)

    walk(table)
    mature = str(max(ages, default=0))
    out = {}
    for pool in table.get("pools", []):
        p = all_chance(pool.get("conditions"), tool, mature)
        if p <= 0:
            continue
        entries = pool["entries"]
        total = sum(e.get("weight", 1) for e in entries)
        got = {}
        for e in entries:
            entry(e, tool, mature, p * number(pool.get("rolls", 1)) * e.get("weight", 1) / total, got)
        times = count_of(pool.get("functions"), tool, mature)
        for name, n in got.items():
            out[name] = out.get(name, 0) + n * times
    return {k: round(v, 4) for k, v in out.items() if v > 0}


def drops(table):
    base = evaluate(table, "N")
    tokens = [f"N:{k}:{v:g}" for k, v in base.items()]
    for tool in ("H", "T"):
        got = evaluate(table, tool)
        if got != base:
            tokens += [f"{tool}:{k}:{v:g}" for k, v in got.items()]
    return tokens
