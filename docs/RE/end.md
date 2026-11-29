# The End fight (1.21.1): rules and where they come from

Sources are wiki pages and PrismarineJS data, not a decompile of the server. Items marked
UNVERIFIED have not been checked against a real server.

## Entity type ids

`pc/1.20.5/entities.json` in PrismarineJS minecraft-data (`dataPaths.json` maps 1.21.1 entities
to it): https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.20.5/entities.json

| entity | id | module |
|---|---|---|
| area_effect_cloud | 1 | `end::world::AREA_EFFECT_CLOUD` (dragon breath cloud) |
| dragon_fireball | 26 | `DRAGON_FIREBALL` (a shield stops it; no gravity) |
| end_crystal | 30 | `END_CRYSTAL` (position is the base, hit box 2x2x2 above it) |
| ender_dragon | 31 | `ENDER_DRAGON` |
| enderman | 33 | `ENDERMAN` (already a `Hostile`) |

## End spikes (pillars)

https://minecraft.wiki/w/End_Spike

- Ten, at `floor(42 cos t), floor(42 sin t)`, t = 36 degrees times i: (42,0) (33,24) (12,39)
  (-13,39) (-34,24) (-42,-1) (-34,-25) (-13,-40) (12,-40) (33,-25).
- Heights are the same set in every world but the assignment to sites is random: radius
  `2 + r/3`, top (bedrock) `76 + 3r` for r = 0..9. The two caged ones are r = 1 and 2 (tops 79 and
  82), wherever they stand. Code reads each pillar from its crystal (top = crystal y - 1) and
  detects the cage from the blocks, never from the site.
- Cage: 73 iron bars, a 5x5 ring three high plus a 5x5 roof (16 x 3 + 25). The crystal sits on
  the bedrock at the top. `Spike::cage` has exactly 73 cells (test). The wiki gives the count, not
  the starting row; the ring starts at the bedrock row (UNVERIFIED by a real world).
- Changed in this step: the old code assumed heights by angle and a 2 high ring.

## Dragon

https://minecraft.wiki/w/Ender_Dragon

- 200 health. Damage to a part other than the head is `d / 4 + min(1, d)`; the head takes `d`.
  `dragon::part_damage`.
- Java: immune to critical hits (parts are not living entities), so the sword just swings
  (the earlier jump-for-crit logic was removed).
- Perched: immune to arrows and tridents. So arrows only in flight, the sword only when it sits.
- Leaves the perch after taking more than 50 damage while perched.
- Phase ids (`DragonPhase`, entity data index 16, an int): 0 circling, 1 strafing, 2 landing
  approach, 3 landing, 4 take-off, 5 landed breath, 6 landed scanning, 7 landed roar, 8 charging,
  9 flying to the portal to die, 10 hovering. `Phase::from_server`. When the server sends it the
  bot uses it; otherwise the motion heuristic of `dragon::phase`. Index 16 follows the mob data
  (living entity 8-14, mob 15): UNVERIFIED on a real server.
- Parts: eight hit boxes (head, neck, body, three tail, two wings). Their entity ids follow the
  dragon's, head first: `head_id(d) = d + 1` (EnderDragon.setId, from memory: UNVERIFIED). The
  head hit box is placed `HEAD_REACH` = 6.5 blocks from the body along the yaw's back side:
  UNVERIFIED, tune live.
- Perch: lands on the highest block at (0,0); breath after 1.25 s if a player is within 20 blocks;
  charge if the player is not near within 5 s; take-off after four breaths.
- Breath cloud: a disc one block tall, 5 to 6 across, 3 s; the harmful part is about 3 to 4 wide.
  Code treats it as radius 3 plus a margin.
- Wings hit for 5, the head for 10, and throw the target.

## Endermen

Looking at one (the vanilla stare test `dot > 1 - 0.025 / distance` with sight) angers it.
A carved pumpkin on the head stops that. `endermen::stares_at`, `Fighter::pumpkin`
(`PumpkinPolicy`): worn when `endermen` of them are within 40 blocks; `aim_with_pumpkin` decides
whether bow shots are still taken wearing it (the pumpkin narrows the view).

## Exit

After the dragon dies an end_portal block pool opens at the fountain; entering it leaves the End.
`kind_of("end_portal")` is air for the body (no collision). Exit walks there off the void edge.
