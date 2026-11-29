# Survival mode: the resource planner

`build-bot survival-plan <schematic> [--have inventory.txt] [--lang en|ko]` prints, without connecting
anywhere, what has to be gathered, crafted and smelted to carry every material of a blueprint.
It plans; it does not play. Code: `crates/mc-bot/src/survival/plan/`.

Inventory file: one `item count` per line (`# comments`), worn tools as `iron_pickaxe 1 @120` (uses left).

## Interface for the executor

```rust
use mc_bot::survival::plan::{plan, wanted_for, Inventory, SurvivalPlan, Task, Action};
let p: SurvivalPlan = plan(&wanted_for(&schematic), &inventory);
```

`SurvivalPlan`:

| field | meaning |
|---|---|
| `tasks: Vec<Task>` | a valid execution order; `tasks[i].id == i`; run them one after another, or in any order that respects `deps` |
| `unobtainable: Vec<Blocked>` | materials survival never gives (`bedrock`, ...), with the chain to the missing item |
| `from_inventory` | what is taken from the starting inventory |
| `leftovers` | surplus of whole recipe outputs, not used afterwards |

`Task { id, action, deps }`. Item and block names are registry names without `minecraft:`.

| `Action` | fields | done when |
|---|---|---|
| `Gather` | `item, count, blocks, breaks, random_drop, tool: Option<ToolUse>, dimension, dig_ticks` | the inventory gained `count` x `item` |
| `Craft` | `item, per_craft, times, table, inputs, pattern` | crafted `times` times; `inputs` are **per craft** |
| `Smelt` | `item, count, input, fuel, fuel_count` | `count` results taken from a furnace |
| `Smith` | `item, count, inputs` | smithing table; `inputs` (template, base, addition) per result |
| `Manual` | `item, count, reason, hint, inputs` | a person provided `count` x `item`; `inputs` (**totals**) are used up |

Rules the executor can rely on:

- **Gather.** Mine any block in `blocks` (best first). `count` is the goal; `breaks` is only an estimate, and
  with `random_drop` (flint from gravel, seeds, ...) keep going until the count is reached.
- **Tool.** `ToolUse { item, required }`: hold that tool or a better one of the same kind. With `required`
  the blocks drop nothing otherwise. Durability is budgeted: when more than one tool is needed, all of them
  are crafted in earlier tasks listed in `deps`. Wear should be spent on the lowest adequate tier first.
  The executor must still watch real durability.
- **Craft.** `pattern` (shaped recipes) is rows split by `/`; a digit indexes `inputs`, `.` is empty, e.g.
  iron pickaxe `000/.1./.1.`. `None` is shapeless. Tags are already resolved to one concrete item per slot kind.
  With `table`, a crafting table must be placed; it is planned (once) before the first task that needs it.
- **Smelt / Smith.** A furnace or smithing table is planned once and is a dependency. `fuel_count` is rounded up
  per task, so a little fuel may remain.
- **Stations** are expected to stay available: place, use, and take back if moving away.
- **Dimension.** `Gather.dimension` is `Overworld`, `Nether` or `End`. The planner does not plan portals or travel.
  Tasks of other dimensions are ordered as late as dependencies allow.
- **Manual.** The executor should stop or ask. `ManualReason`: `MobDrop`, `Loot`, `SilkTouch`, `WorldAction`
  (strip, harden concrete, oxidize, till, shear), `FillBucket`, `NoSource`.
- The same input always gives the same plan.

Digging time: `survival::plan::tools::dig_ticks(block, tool, DigMods)` returns ticks (`Some(0)` instant,
`None` unbreakable). Per tick, progress is `speed / hardness / (30 if the held item gets drops, else 100)`.
`speed` is the tool's tier speed on blocks it mines (wood 2, stone 4, iron 6, diamond 8, netherite 9,
gold 12), else 1; Efficiency adds `level² + 1` when speed > 1; Haste multiplies by `1 + 0.2 × level`;
head under water multiplies by 0.2 (no Aqua Affinity) and being off the ground divides by 5.
`can_harvest` applies the tier rules (stone tier: iron, copper, lapis; iron: gold, redstone, diamond,
emerald; diamond: obsidian, ancient debris).

## How it chooses

- Every item gets one cheapest method (mine, craft, smelt, hand-work) by relative cost. A choice that would
  need itself is rejected, so ingot/block/nugget loops cannot happen. What the inventory already holds is
  used first, including un-compressing a held block, and wanted materials are set aside before anything else.
- Tools: only what is needed (wood, then stone from 16 blocks on, iron/diamond where required). A speed tool
  for hand-diggable blocks is made when it saves at least a minute of digging.
- Fuel: coal or other fuel already carried if one kind covers the job, otherwise coal is mined.
- Equal tasks are merged when no dependency forbids it.

## Limits

1.21.1 data only. No travel, search, food, combat or lighting. No Fortune or Silk Touch. Stonecutting is not
used. Costs and `dig_ticks` ignore walking. Which blocks occur in nature, which items need a person, and the
relative effort values are hand-written (`natural.rs`, `manual.rs`) and are judgement, not game data.

## Data provenance

`plan/tables/v767.txt` is generated by `tools/re/gen_survival.py` from the official 1.21.1 server
(SHA-1 checked download, see `tools/re/README.md`): the vanilla datapack (recipes, item and block tags,
block loot tables), the data generator's `items.json` (stack size, durability) and block hardness read by
`tools/re/DumpHardness.java` from the user's own jar. Fuel burn times are listed in the script as facts.
The tool and digging rules were read from the decompiled server and re-implemented. Only registry names and
numbers are committed; no Mojang code or files.

Regenerate:

```
java -cp "named-server.jar;<libraries>" DumpHardness.java > hardness.txt
python -I tools/re/gen_survival.py --data <data/minecraft> --items <reports/items.json> \
    --hardness hardness.txt --out crates/mc-bot/src/survival/plan/tables/v767.txt
```

The tests execute the plan for every single item, and for all of them at once, on a virtual inventory that
checks recipes, stations, fuel, tool tiers and durability.

## The gather loop (`build-bot survival`)

```
build-bot survival <schematic> <host:port> --gather-area x1,z1,x2,z2 [--name N] [--state FILE] [--minutes N] [--seed N]
build-bot survival --want iron_ingot=3 <host:port> --allow-gather-anywhere
```

1.21.1, offline mode. It gathers, crafts and smelts until every material is carried or in a chest it
placed. It does not build. It digs in the world, so it refuses to start until you say where:
`--gather-area x1,z1,x2,z2` (repeatable; nothing outside is dug, except taking back its own blocks),
or `--allow-gather-anywhere`, which prints a warning that builds may be damaged. `--protect` areas are
excluded either way. The state file is tied to the server address and the wanted items.
Exit codes: 0 done, 3 a person is needed, 4 stuck, 5 interrupted (run again to resume).

Code: `crates/mc-bot/src/survival/run/`. The loop drives the `Body` trait; `hands*.rs` implements it
with the action layer, and the tests run it on a synthetic world.

- **Replanning.** After every task the plan is made again from what is carried and stored, which covers
  broken tools, items lost at death and restarts. The state file keeps only places (stations, chests,
  death place, start) and chest contents.
- **Sources.** Nearest blocks in the loaded chunks. Ores count only when a face is open (no x-ray);
  otherwise the bot digs stairs to the ore's level and tunnels in a serpentine. Logs count only with
  leaves nearby. Other woods stand in for oak unless the blueprint names a wood.
- **Ways.** A* on foot: walk, jump, drop up to 3, stairs, bridge, pillar. It never digs straight
  down, next to a liquid or under falling blocks, and avoids lava.
- **Other people's work.** It only digs clearly natural terrain (not cobblestone, sandstone, planks or
  other processed blocks), nothing within 2 blocks of a crafted block, logs only as part of a tree
  rooted in soil with wild leaves (never beside player-placed leaves), and its own recorded scaffold.
  It also refuses ground within 6 blocks (4 up or down) of farmland, paths, crops, torches, doors,
  beds, glass or chests; flat walls one block thick (3x3 or more); small box shaped rooms; and logs
  lying three or more in a level row. `--protect x1,z1,x2,z2` forbids digging and placing in an area.
  It only ever takes back its own crafting table and furnace; chests are never broken.
- **Stations** are reused while near and picked up before gathering. A nearly full inventory is emptied
  into a chest. The bot eats carried food, and after a death respawns and goes back for the drops.
- **Combat hook.** `guard::Guard` is called between moves and digs. The command installs `CombatGuard`,
  which hands the bot to `survival::combat` while a mob is within its engage range. Not tested live
  together with the loop.
- **`--seed`** (your own world's seed) is only used to head for a forest when no tree is loaded.

**Residual risk.** The rules judge shapes and nearby blocks; they cannot know who placed a block,
and the structure checks are guesses. Still taken for terrain: natural-block builds lower than three
or narrower than three (garden walls, mounds, one wide pillars including upright log posts beside a
tree), walls two or more blocks thick, solid earthworks, irregular or large (over 7 blocks) rooms,
roofless shapes with curved or stepped walls, and parts of farms and villages farther than the radius
above from any sign of people. Unloaded blocks show no signs. The checks can also refuse natural
ground (thin ledges, box shaped caves or the bot's own excavations). Only `--gather-area` kept well
away from builds, and `--protect` with a generous margin, are dependable.

Not covered: food gathering, the Nether and End, smithing, mob drops (reported as "a person is needed"),
water crossings, and building.

### Live check of the loop (vanilla 1.21.1, normal world, peaceful, 2026-11-29)

`--want iron_ingot=3 --seed <world seed>`, new player with an empty inventory. Logs, planks, sticks,
crafting table, wooden pickaxe, cobblestone, stone pickaxe (first run, stopped by its 3 minute limit);
resumed from the state file: 3 raw iron (stairs down to an exposed vein near y=20), furnace, 3 iron
ingots, exit 0 about 3 minutes later. The server's saved player data showed the ingots; nothing was
given over RCON. Coal was not needed (planks served as fuel).

Fixed after failures on natural terrain: bots in or surrounded by water (they now wade out, or swim at
the surface when there is no dry way), tree tops (a fall of up to 6 blocks from leaves, up to 3
health), and lily pads (no footing). Not exercised live: chests, death recovery, bridging over wide
gaps, protected areas and combat. `SURVIVAL_DIAG=1` prints the surroundings when no way is found.

## Nether combat: design notes only

Nothing here is implemented or simulated. It turns the needs list in docs/PROGRESS.md into a design.
Server behaviour must be read and written into docs/RE before any constant is chosen.

| need | design idea |
|---|---|
| Ghasts | Track fireballs as their own entity kind, never as a `Hostile`. In sight of a ghast, answer "unsafe to bridge". Take cover first; deflecting needs its own aim and timing trial. |
| Blazes | Treat like skeletons for cover (`cover_from_archers`), with fire damage and a burst of three shots. Collect rods only after the room is quiet. |
| Piglins | A gear rule (one gold armour piece) checked before entry. A no-open, no-break list for their chests and gold blocks. Brutes count as `Flee`. |
| Zombified piglins | Never in the allowlist, so never a target. Count them as bystanders for the sweep rule, but not as players for the berth. |
| Hoglins, magma cubes, wither skeletons | Extend `near_drop` to their longer knockback. Retreat goals must also pass `nether::hazard::safe_stand`. |
| All fights | Run the route searches on a grid wrapper (as `shun.rs` does for players) that closes every cell failing `safe_stand`. |

Order of work: the wrapper grid and its scenarios in the simulator, then one mob kind at a time.
Each new kind needs its own allowlist test showing that neutral mobs and players stay untargetable.
