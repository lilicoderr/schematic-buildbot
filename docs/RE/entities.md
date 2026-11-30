# Entity type ids and entity-data indices (1.21.1, protocol 767)

All named constants live in `crates/mc-bot/src/data/entities.rs`; unit tests there check them against the
checked-in registry snapshot `crates/mc-bot/src/data/entities_1_21_1.txt`.

## Sources
- Type ids: PrismarineJS minecraft-data, `data/pc/1.20.5/entities.json` (`dataPaths.json` maps `pc.1.21.1.entities`
  to `pc/1.20.5`; the entity registry did not change between 1.20.5 and 1.21.1).
  https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.20.5/entities.json
- Data indices: minecraft.wiki "Java Edition protocol/Entity metadata", last revision before 2024-09-01
  (revid 2769476, 2024-04-21, 1.20.5/1.21 era; fetched via the MediaWiki API), whose tables list fields in
  order and by parent class. Index = class layout: Entity 0-7, LivingEntity 8-14, Mob 15, the class's own fields from 16
  (Ageable mobs add baby at 16). The current wiki page (26.x) is NOT usable: e.g. slime size moved to 18 there.
- No server-generated registries.json exists in the repo (docs/RE has no entity report).

## Wrong values found and fixed
- Ghast fireball type was 41 (that is `firework_rocket`); the registry name `fireball` is 62. Fixed (`FIREBALL`).
- Piglin baby flag was read from index 16 (that is "immune to zombification"); baby is 17. Fixed with a test.
- Blaze `small_fireball` (94) was treated as an unknown bystander; now listed as lifeless like other projectiles
  (it is not tracked as a dodgeable projectile; that would be a behavior change).

## Verified unchanged
eye_of_ender 39, end_crystal 30, ender_dragon 31 (head part = dragon+1, per EnderDragon.setId), area_effect_cloud 1,
dragon_fireball 26, enderman 33 (screaming 17, stared 18), piglin 78, blaze 8 (flags idx 16 bit 0), slime 93 /
magma_cube 67 (size idx 16), mob flags 15 (bit 2 aggressive), entity flags idx 0 bit 0, dragon phase 16,
chicken 19, cow 22, pig 77, rabbit 84, sheep 87, item 58 (data idx 8), arrow 4, player 128, experience_orb 38,
evoker_fangs 36, armor_stand 3, and every id in `combat/mobdata.rs` (test `profile_names_match_registry`).

## Remaining unverified
- Dragon head part id (dragon+1) and its model offset come from source knowledge, not a data file.
- Entity-data indices are derived from the wiki class tables for ~1.20.5, not from a 1.21.1 server report.
- Files owned by another agent were checked read-only and hold correct ids: nether/barter.rs (piglin 78, brute 79),
  stronghold/eyes.rs (eye_of_ender 39).

## Boats (rowing)

Entity type `boat` = 10 (chest_boat = 17), from `entities_1_21_1.txt`. Packet ids checked against the 1.21.1 server report `packets.json` (mc-re-cache `work/reports/reports/`): serverbound interact 22, move_vehicle 30, paddle_boat 31, player_input 38, use_item 57; clientbound set_passengers 95. Field layouts (move_vehicle f64x3 + f32x2, paddle_boat bool x2, player_input f32 f32 flags) are from memory of 1.21.1, not yet live-checked.
