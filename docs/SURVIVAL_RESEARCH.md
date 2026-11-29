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
  health<6; eat when hunger<=10 or (hunger<=19-ish and health<14); "perfect fit" eating when hunger<=15 and the best food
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
