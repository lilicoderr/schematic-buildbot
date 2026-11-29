# Navigation research: what the best open-source bots do

Inspiration only. Baritone is LGPL-3: no code was copied or pasted; everything in
`crates/mc-bot/src/navx/` is written from scratch from the publicly described ideas.
Sources read (public docs only, no source code copied): see the Sources section below.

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

## Sources and what we took from them

- Baritone settings, https://baritone.leijurv.com/baritone/api/Settings.html : jumpPenalty 2, blockPlacementPenalty 20,
  blockBreakAdditionalPenalty 2 (tie-breaker), costHeuristic 3.563 (just under the walk cost, keeps A* near-optimal),
  primaryTimeoutMS 500 / failureTimeoutMS 2000 (search ends on time, not only on nodes), maxFallHeightNoWater 3,
  pathCutoffFactor 0.9 / pathCutoffMinimumLength 30 (only follow the first 90% of a long path, then replan),
  maxCostIncrease 10 (replan when a move gets that much dearer), splicePath, sprintAscends (sprint-jump a block early).
  Taken: cost-ordered moves with a small jump penalty, fall limit 3, replan on cost change (our legality check),
  node-budget cut with partial path. Not yet taken: wall-clock timeouts, 90% cutoff, splicing the next segment early.
- Baritone features, https://github.com/cabaletta/baritone/blob/master/FEATURES.md : segmented calculation (end on goal,
  timeout, or repeated reach of the loaded-chunk edge), best-node-by-coefficient backoff for the segment to execute,
  chunk cache simplified to AIR/SOLID/WATER/AVOID, goal types Block/XZ/YLevel/Near/GetToBlock/Composite, fall up to 3
  (more only into water), avoidance of fire, magma, lava-adjacent corners and breaking blocks that touch liquid.
  Taken: Goal enum with Any (composite), partial path segments (`walk_toward`), unloaded = wall, lava-neighbour rule.
- mineflayer-pathfinder, https://github.com/PrismarineJS/mineflayer-pathfinder : goal types incl. GoalNear, GoalXZ, GoalY,
  GoalGetToBlock, composite any/all; movement config canDig/allowParkour/allowSprinting/liquidCost/maxDropDown 4;
  thinkTimeout and per-tick planning slices; path_update states success/partial/timeout/noPath; path_reset reasons
  (block_updated, chunk_loaded, goal_moved, stuck ...). Taken: `Cfg` switches (can_break/can_place/max_fall), Navigator
  replans on block changes, partial status.
- AltoClef wiki, https://github.com/gaucho-matrero/altoclef/wiki/1:-Documentation:-Big-Picture : several task chains run at
  once and the highest priority acts (user, then mob defense and food preempt); goals are resource trees (skip what the
  inventory has, shared sub-trees defined once); failure modes (alternating between equidistant targets, unreachable
  targets) are handled by committing to a target and marking blocks unreachable. Not implemented here; kept as the
  next gap (task graph). Our survival queue already preempts for combat/food.
- Voyager, https://github.com/MineDojo/Voyager : verified skills stored as reusable code, curriculum for exploration.
  Out of scope for navigation; noted only.

## Integration status (this PR)

`survival/act/walk.rs` `walk_within` now asks navx first (`MCBOT_NAVX=0` turns it off) through `ChunkGrid`, and only
uses a plan the walker can do completely; otherwise the old `Terrain::route` runs unchanged. `walk_route` sprints on
straight level runs of 3+ steps when food > 6. `walk_toward(goal, segments)` walks far goals in budgeted segments.
Never unit-tested against a real server: unverified live.
