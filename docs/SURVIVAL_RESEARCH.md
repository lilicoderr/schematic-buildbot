# Survival research: empty inventory to diamond gear without dying

Status: research and design only. No code changed. Ideas are learned from the projects below; no code was copied.
Our bot: `crates/mc-bot/src/survival/` (plan, run, act, combat, goal.rs). Evidence from our live soaks: empty to full
iron kit once in about 25-30 min; another run died 4 times (zombie, spider, creeper x2) at low health with no food, the
stone phase took 11 min, "moved too quickly" bursts after a death, and a respawn that sometimes returned no position.

## 1. Sources and licenses

| Source | License | What was read | Used for |
|---|---|---|---|
| [AltoClef](https://github.com/gaucho-matrero/altoclef) (archived 2024, Fabric + Baritone) | MIT | README; wiki [Big Picture](https://github.com/gaucho-matrero/altoclef/wiki/1:-Documentation:-Big-Picture); `chains/MobDefenseChain`, `FoodChain`, `WorldSurvivalChain`, `MLGBucketFallChain`, `DeathMenuChain`; `tasks/speedrun/BeatMinecraft2Task` + `BeatMinecraftConfig`; `tasks/resources/CollectFoodTask` | chain priorities, food thresholds, stage order, beds |
| [Baritone](https://github.com/cabaletta/baritone) ([SETTINGS](https://github.com/cabaletta/baritone/blob/master/SETTINGS.md), [USAGE](https://github.com/cabaletta/baritone/blob/master/USAGE.md)) | LGPL-3.0 (ideas only, never copy) | `Settings.java` names and defaults; `mine` command | mining/avoidance settings |
| [mineflayer-pvp](https://github.com/PrismarineJS/mineflayer-pvp) | MIT | README | melee/shield/bow behaviours |
| [mineflayer-collectblock](https://github.com/PrismarineJS/mineflayer-collectblock) | MIT | README | queue + deposit when full |
| [mineflayer-tool](https://github.com/TheDudeFromCI/mineflayer-tool) | MIT | repo description | best tool per block/weapon |
| [mineflayer-auto-eat](https://github.com/link-discord/mineflayer-auto-eat) | MIT | README options | eat thresholds, banned foods |
| [Minecraft Wiki: Diamond Ore](https://minecraft.wiki/w/Diamond_Ore) | CC BY-NC-SA (facts only) | 1.18+ generation | mining level |

Caveat: AltoClef is a client mod with Baritone doing pathing and mining; our bot is a protocol client with its own
navigation. Thresholds below are copied as design hints, to be tuned in our soaks, not as truths.

## 2. What the references do

### AltoClef: chains and preemption

- Several task chains run at once; each tick the chain with the highest priority number executes. The user task
  (for example "get diamond") is the normal one; defense chains preempt it by returning a higher number and release
  it when they return a low one (the wiki describes this as a workable compromise, not an ideal one).
- `MobDefenseChain` priorities (read from source): universally dangerous mob near (wither skeleton within ~6 blocks;
  any hostile "dangerous" when health < 10) -> 70, run 30 blocks; creeper with a lit fuse -> `50 + fuse*50`, run to
  10 blocks; projectile close -> 65 (dodge, skipped while eating); `isInDanger` (armor<=15 & health<3, armor<10 &
  health<10, armor<5 & health<18) -> 70 run away; annoying hostiles near (5 blocks, 18 for skeletons/witches):
  `canDealWith = ceil(armor*3.6/20 + swordDamage*0.8) + 1`; if that exceeds the count of hostiles -> kill them (65),
  else flee 30 blocks (80). Also puts out fire it stands in and runs a "force field" melee on adjacent mobs.
- `FoodChain`: returns 55 only while it can eat and needs to. Config defaults: always eat when on fire/withered and
  health<6; eat when hunger<=10, or when health<14 and hunger is not full; "perfect fit" eating when hunger<=15 and the best food
  exactly fills the gap; below 8 health prefer saturation; rotten flesh penalty 100; **"run, don't eat"** when health<3
  and hunger<3; "can tank hits and eat" only with armor>=15.
- `WorldSurvivalChain` (100/90): lava/fire/drowning, water-bucket extinguish, portal-stuck timer. `MLGBucketFallChain`
  (100): water-bucket landing. `DeathMenuChain`: waits 2 s on the death screen, then requests respawn. Higher than
  mob defense on purpose: environment kills beat mob handling.
- `BeatMinecraft2Task` order in the Overworld: iron gear first, then bed(s) if seen, then food (`foodUnits` 220 hunger
  units, `minFoodUnits` 10 as a floor), then diamond gear, then Nether. Config: `sleepThroughNight=true`,
  `requiredBeds=10`, `alwaysCookRawFood`, `minBuildMaterialCount 5 / buildMaterialCount 40`, 12-14 eyes. It sleeps
  through night when a bed is at hand and sets spawn near the end portal.
- `CollectFoodTask`: preference order beef, pork, then others; fish heavily penalised; sums "potential" food units
  (raw counted as cooked), and when potential >= need it stops hunting and smelts/crafts bread. Hay/wheat to bread.

### Baritone (mining)

- `legitMine` + `legitMineYLevel` (default -59): only mine ores it can see, otherwise explore at that Y; a plain
  `mine` target uses cached ore locations with `exploreForBlocks`.
- Mob avoidance (`avoidance`, `mobAvoidanceRadius` 8, `mobAvoidanceCoefficient` 1.5), `blocksToAvoid`,
  `blocksToDisallowBreaking`, `maxFallHeightNoWater` 3, `allowWaterBucketFall`, `backfill`, `itemSaver`, `autoTool`,
  `mineScanDroppedItems` (walk to drops after mining), `minYLevelWhileMining`.

### mineflayer ecosystem

- auto-eat: eat when hunger <= `minHunger` (default 15) or health <= `minHealth` (14); banned foods rotten flesh,
  pufferfish, chorus fruit, poisonous potato, spider eye; modes foodPoints / saturation / effectiveQuality.
- pvp: approach/attack loop with shield blocking and bow; collectblock: queue, auto-deposit to a chest when full;
  tool: best tool and weapon selection. All three are small libraries, with no stage planning or death policy.

### Minecraft facts for 1.18+ ore

Diamond triangular distribution peaks near the bottom: deepslate diamonds are most common at Y -58/-59, range 16 to -63;
several batches discard 50-100% of ores that touch air, so caves expose fewer diamonds than buried tunnels
([wiki](https://minecraft.wiki/w/Diamond_Ore)). Iron has two peaks (around Y 16 and 232), coal wide at Y 48 ish
(from our own `explore::mining_level` table, which already uses 16 for iron and 48 for coal).

## 3. Our bot against the references

Have = implemented and tested; Partial = exists but narrower than the reference; Missing = absent (checked by reading
`run/`, `act/`, `combat/`, `goal.rs`).

| Topic | State | What we have / lack |
|---|---|---|
| Task graph from empty to gear | Have | `plan/` solves craft/smelt/gather deps; `goal.rs` stages (diamond: pickaxe, sword, armor); replans each round (`run/runner.rs`) |
| Dragon flow | Partial | Nether leg is a separate command (`nether/`); no blaze/pearl/eyes/stronghold/end planning in `goal.rs` |
| Food when needed | Partial | `run/junk.rs::food_step` eats at food<=14, cooks raw, hunts, plants; `run/hunt.rs::food_first` only fires at food<=12 and nothing edible held and prey in sight; `RESERVE.food 12` is only a post-goal reserve |
| Food before risk | Missing | No food stock gate before underground/diamond stage (AltoClef: `minFoodUnits`/`foodUnits`, food task ordered before diamond) |
| Eat-vs-run rule | Partial | `combat/survive.rs::eat` waits for safety; no "health<3 and hunger<3: run" and no armor-gated "tank and eat" |
| Mob-defense preemption | Partial | `run/guard.rs` hook between moves; `run/fight.rs::engages` binary (fight/give up, 30 s cap); no numeric priorities versus environment/food/dodge |
| Fight-or-flee sizing | Partial | `care::creeper_plan` uses armor/shield/bow; no general "can we beat N hostiles with this armor and sword" formula (AltoClef `canDealWith`) |
| Vulnerability gate | Partial | `care::is_hurt` (hurt <12, fit at 16 and food 18), `may_dig_down` >=14 health; no armor-aware vulnerable test, no retreat to surface/shelter when vulnerable at depth |
| Environmental hazards | Partial | `act/safety.rs`, `run/safety.rs`, `combat/bucket.rs`, `shelter.rs`, `pillar.rs`; no top-priority lava/fire/drown duty above everything |
| Death recovery | Partial | `run/death.rs` decides whether to fetch drops (5 min despawn); `recover.rs`; replans after death. No respawn handshake, no post-death cooldown, no spawn point (bed) |
| Respawn robustness | Missing | Live: respawn sometimes gives no position, "moved too quickly" bursts. Grep finds no code path for either |
| Mining levels | Partial | `run/explore.rs::mining_level` iron 16, diamond -54 (peak is -58/-59), lapis 0, gold -16; stairs down, spiral tunnel; `vein.rs` follows veins up to 48, tier order, torch gap 8 |
| Branch mining | Missing | Single spiral tunnel, not parallel branches 2-3 apart; no air-exposure reasoning |
| Inventory/throwaway | Have | `run/junk.rs` waste list, block reserve 64, chests (`hands_chest.rs`), spare pickaxe (`care::spare_pickaxe`) |
| Night / beds | Missing | `Body::is_night` only blocks land travel when hurt; no bed craft, no sleep, no spawn set |
| Armor/tool upgrade order | Partial | `plan/upgrade.rs`, `gear.rs`, `run/gear_pick.rs`; diamond pickaxe, sword, then armor. Iron armor is not a hard gate before the cave/diamond phase |
| Speedrun heuristics | Missing | No time budget per stage, no fastest-source choices (villages, chests, ruined portals, lava pools with water buckets) |
| Travel safety | Partial | `travel.rs` replans up to 12 times, `ground.rs` falls/liquids; no mob-avoid cost in routes (Baritone `mobAvoidance*`) |

## 4. Top 5 improvements (ranked by expected impact on "empty to diamond gear without dying")

The 4 deaths share a cause chain: low health, no food, weak armor in dark or cave areas. The first three attack that
chain at the source (stock food, do not descend unready, react in a defined order); the last two cut the cost of the
deaths that remain and shorten time underground.

### 1. Food stock gate and eat policy (stop descending hungry)

Why: all 4 deaths were low-health with no food; AltoClef orders food before diamond and keeps a minimum floor.
Design:
- New `survival/run/foodplan.rs` (pure): `food_units(inv)` (hunger points as if cooked, raw counted, like AltoClef
  potential), `Stage {Surface, Underground, Nether}`, `need(stage) -> (min, want)`. Start Underground min 10 / want 40
  hunger points (about 7 cooked beef), Nether 20 / 80; tune in soaks.
- `run/replan.rs::current_plan`: when the next stage is Underground and `food_units < want`, put hunt/cook targets
  ahead of mining tasks. This extends `hunt.rs::food_first`, which today needs food<=12, nothing edible held, prey in sight.
  Allow `farm.rs` and bread from wheat as second sources, and a wider hunt radius.
- `run/runner.rs`: refuse dig-down and cave tasks below `min` (soft failure, surface, food task); when
  `food_units < min` while deep, walk back up the stair path (reuse the way-up logic in `care.rs`).
- `run/junk.rs::food_step`: keep eat at food<=14, add eat when health<14 and food<20, and when burning with health<6.
- `combat/survive.rs::eat`: add "run, do not eat" (health<3 and food<3) and "eat under pressure only with armor>=15".
- Tests: `foodplan` unit tests; `run/tests.rs` with `mock_body` where no prey exists for 2 minutes: the bot stays on
  the surface and never calls `explore_underground`; `care_run_tests.rs` for eat thresholds. Soak metric: deaths with food 0.

### 2. Readiness gate per stage (armor and weapon before cave/diamond depth)

Why: AltoClef gets iron gear before diamond hunting and treats armor<10 with health<10 as vulnerable.
Design:
- `survival/goal.rs::stages`: insert an explicit Underground gate before the diamond stages: iron sword, iron
  chestplate and helmet at minimum (armor points >= 10 via `combat/gear.rs`), shield, 16 torches, 64 blocks and the
  food gate from #1. `RESERVE` stays; the iron kit becomes a prerequisite stage rather than a parallel plan.
- `run/care.rs`: add `vulnerable(armor, health)` (armor<=15 and health<3, armor<10 and health<10, armor<5 and
  health<18) and use it in `may_dig_down` and `explore.rs::explore_underground`; when vulnerable at depth, go to the
  nearest sealed cell (`combat/shelter.rs`) or up, and heal before continuing.
- Tests: `care_tests.rs` table of (armor, health); `plan/progression_tests.rs` stage order and gate; mock run starting
  with stone tools never enters Y<0 before the gate holds.

### 3. Priority arbiter above guard and care (AltoClef chain idea)

Why: our hook is "fight if engaged, else continue"; eating, creeper retreat, dodging and hazards can contradict.
Design:
- New `survival/run/arbiter.rs` (pure): `Duty {Hazard 100, Flee 80, Danger 70, Dodge 65, Fight 65, Creeper 50+fuse*50,
  Eat 55, Task 0}` and `pick(&Facts) -> Duty`. Facts come from `combat/view.rs` and `care::Facts`.
- `capacity(armor, sword_damage, count)` = `ceil(armor*3.6/20 + dmg*0.8) + 1`; fight when capacity > hostiles, else
  flee (`combat/survive.rs::flee`). Replaces the binary `fight.rs::engages` call in `CombatGuard::watch`.
- Hazard duty wraps `act/safety.rs` and `combat/bucket.rs` so lava, fire and drowning preempt fights.
- Keep `LONGEST_FIGHT` 30 s and the given-up memory as hysteresis; log the winning duty per tick so soaks show who
  held the body.
- Tests: table-driven `arbiter_tests.rs` (fused creeper beats eat; hazard beats all; capacity boundary); replay with
  `combat/sim_tests.rs` using the zombie, spider and 2 creeper scenes.

### 4. Respawn handshake, post-death cooldown, bed spawn

Why: the live run got no position after respawn and "moved too quickly" bursts (likely moves sent before the teleport
is confirmed or from a stale position). AltoClef waits 2 s on the death screen then respawns, and sets a bed spawn.
Design:
- `act/session.rs` and `run/body.rs`: after death or any server position packet mark `pose_stale`; send no move
  packets until a position and teleport id are received and confirmed; resend respawn once, again after 3 s, then fail
  loudly. One move per tick for 1 s after a teleport.
- `run/death.rs`: `RESPAWN_COOLDOWN` (about 3 s idle, then eat and equip armor from `carried` before any task); count
  deaths in `run/state.rs`; after the 2nd death in 10 min stay on the surface and redo the food and gear gates.
- Bed: add the bed recipe (3 wool, 3 planks) to the planner data; wool from sheep via `hunt.rs`; new `run/sleep.rs`:
  place a bed at the surface base and sleep when `is_night`, which resets spawn and skips the night.
- Tests: `mock_body` respawn script (no position for 2 ticks) emits no moves; `death.rs` unit tests; `run/tests.rs`
  night cycle with a bed.

### 5. Diamond-level branch mining and a faster stone phase

Why: less time underground means fewer fights; the stone phase took 11 min; our diamond level is 4 blocks high.
Design:
- `run/explore.rs::mining_level`: diamond and redstone to -58, never below -59; iron stays 16.
- New `Explorer` mode `Branch {spacing 3, length 24}`: a corridor at the level with side branches every 3 blocks, 2 high,
  torches by `vein::torch_due`, vein-follow on sight (`vein::vein`). Prefer buried ore (ore touching air is often
  discarded at generation): scan wall blocks of the tunnel from the `View` before walking, no extra packets.
- Lava rule below Y -54: never step into unseen liquid; `vein::stair_down` already refuses liquid; add "cover lava with
  cobble" in `act/place.rs`.
- Stone phase: in `plan/solve.rs` order wood, table, wooden pickaxe, stone pickaxe, take spare planks, and smelt in
  one batch; do coal and iron in one trip to Y 16; craft the iron tools in one furnace pass. Record per-stage seconds in
  `run/state.rs` and print them at the end of a soak.
- Tests: branch generator unit tests in `vein.rs` (spacing, no liquid, torches); explore mock with ore at Y -58; stage
  timing as a budget warning in `progression_tests.rs`, not a hard failure.

## 5. Not recommended now

The dragon flow (blazes, pearls, eyes, stronghold, bed strategy in the End) is large and depends on a reliable first
stage; do it after 1-4 give a death-free diamond run. Baritone-style mob-avoid routing is later: `travel.rs` replans
are enough until deaths in transit show up in soaks.

## 6. Verification plan

Run the existing soaks with fixed seeds before and after each item and compare: deaths, deaths with food 0, minutes to
iron kit, minutes to first diamond, count of "moved too quickly" lines. Items stand alone; merge order 1, 2, 3, 4, 5.
