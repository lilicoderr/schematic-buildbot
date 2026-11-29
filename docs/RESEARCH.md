# Navigation research: what the best open-source bots do

Inspiration only. Baritone is LGPL-3: no code was copied or pasted; everything in
`crates/mc-bot/src/navx/` is written from scratch from the publicly described ideas.
Sources studied by description/docs knowledge: cabaletta/baritone, AltoClef, PrismarineJS
mineflayer-pathfinder, Voyager skill library. Not re-fetched live in this pass.

## Comparison (have / partial / missing)

| Feature | Baritone | AltoClef | mineflayer-pathfinder | Ours before | Ours now (navx) |
|---|---|---|---|---|---|
| A* with per-move costs | yes (tick costs) | uses Baritone | yes | partial (fixed 4/6/14) | have |
| Diagonal, ascend, fall moves | yes | via Baritone | yes | partial (4-dir only) | have |
| Fall damage cost / water landing | yes | via Baritone | partial | missing | have |
| Ladder / vine climb, swim | yes | via Baritone | partial | missing | have |
| Lava / cactus avoidance, near-lava penalty | yes | yes | partial | missing | have |
| Break/place costs: tunnel, bridge, pillar, dig down | yes | yes | yes | partial (scaffold only) | have |
| Goal types: block, near, XZ, Y, composite | yes | yes | yes | missing (closure) | have |
| Node budget + partial path fallback | yes (timeout, best-so-far) | yes | yes | missing (None) | have |
| Incremental replan on block change | yes (segmented) | yes | yes | missing | have (Navigator) |
| Parkour / sprint jumps | yes | yes | yes | missing | out of scope (optional) |
| Path splice / cutoff when world changes | yes | yes | partial | missing | partial (touched-cell check) |
| Chunk cache for long-distance goals | yes | yes | no | missing | missing |
| Mob avoidance | partial | yes | partial | partial (combat module) | missing |
| Sprint/jump timing control | yes | yes | yes | partial | missing |
| Resource task graph (AltoClef task chain) | no | yes | no | partial (survival queue) | missing |
| Skill library of verified programs (Voyager) | no | no | no | missing | missing |

## Prioritized gaps

1. Cost model and goal types (done): needed by everything else.
2. Partial paths + replanning (done): unblocks long walks and changing worlds.
3. Wire `navx` into `survival/act` through a `Grid` adapter over the chunk cache (next).
4. Long-distance: plan in segments toward a far goal over known chunks; treat unknown as impassable or high cost.
5. Sprint/jump execution timing in the walker (consume `MoveKind`).
6. Mob-aware costs (feed hostile positions as a cost layer); owned by combat.
7. Task graph for ore/resources (get X -> need pickaxe -> need planks ...).
8. Tunnel stair-up, gravel/sand fall checks, parkour (optional).

## What navx implements

Moves: walk, diagonal (no corner cutting), ascend, fall (damage beyond 3, none into water),
ladder up/down, swim up/down, tunnel (breaks counted), dig down, bridge, pillar. Lava is never
entered or broken beside; lava/hazard neighbours add cost. Goals: Block, Near, Xz, Y, Any.
`plan` stops after `max_nodes` and returns the path to the most promising cell
(`complete == false`). `Navigator` replans when a changed block touches the remaining path,
when a move stops being legal, or when a partial path is used up.

Known simplification: placed/broken blocks along one path are not fed back into the search state.
