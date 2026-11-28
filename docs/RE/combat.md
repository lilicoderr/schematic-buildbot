# Combat facts, 1.21.1 (protocol 767)

Written from reading the decompiled official server. No code is copied.

## The four mobs

| | zombie | skeleton | creeper | spider |
|---|---|---|---|---|
| entity type id | 124 | 91 | 23 | 100 |
| health | 20 (armour 2) | 20 | 20 | 16 |
| speed attribute | 0.23 | 0.25 | 0.25 | 0.30 |
| ground speed, blocks/s | about 2.3 | about 2.75 | about 2.75 | about 4.0 |
| damage on normal | 3 | arrow, about 3 to 5 | explosion | 2 |
| box width x height | 0.6 x 1.95 | 0.6 x 1.99 | 0.6 x 1.7 | 1.4 x 0.9 |

A player walks at 4.3 and sprints at 5.6 blocks/s, so sprinting outruns all four.

### Melee (zombie, spider)
A mob hits when its box, grown horizontally by sqrt(2.04) - 0.6 = 0.828, intersects the
target's box, and it has line of sight. The test is per axis: centre offsets under about 1.43
(zombie) or 1.83 (spider) on both x and z. After a hit it waits 20 ticks.

### Skeleton bow
It stops walking within 15 blocks once it has seen the target for 20 ticks, then strafes and
backs away when closer than about 7.5. It draws for 20 ticks (living-entity flag "using item"),
fires at speed 1.6 blocks/tick (gravity 0.05, inaccuracy 6 on normal), then waits 40 ticks on
normal (20 on hard). With no sight it drops the draw after 60 ticks.

### Creeper
Swelling starts when its target is within 3 blocks (squared distance under 9). The swell
direction turns negative when the target is farther than 7 blocks or out of sight. The fuse is
30 ticks and the counter runs down again one per tick after a cancel. It stands still while
swelling. Explosion power 3 (6 when charged): damage reaches 2 x power blocks;
with f = (1 - distance / 6) x exposure, damage = (f*f + f) / 2 x 42 + 1
(43 at the centre, about 17 at 3 blocks). A shield blocks it when faced.

### Spider
Climbs whatever it collides with horizontally (flag bit 1), so walls do not stop it; it is too
wide for a 1-wide gap at ground level. It leaps (vertical 0.4) from 2 to 4 blocks away. It only
picks a new target when the light factor f/(4-3f), f = light/15, is under 0.5 (light under 12);
in bright light an attacking spider may give up (1 in 100 per check). A hurt spider fights back.

## The player's attack
- The vanilla client reaches 3.0 blocks from the eye (1.62) to the target's box. The server
  tolerates 1 block more; the bot does not use that tolerance.
- The server does not check sight for attacks. The bot requires an unobstructed eye ray and
  turns to the target first.
- Charge time is 20 / attack speed ticks: sword 12.5 (speed 1.6), iron axe 22.2 (0.9), stone
  axe 25 (0.8). Damage scales with 0.2 + 0.8 x charge^2. Changing the held item restarts it.
- Sword damage: stone 5, iron 6. Axe: stone 9, iron 9.
- A charged sprinting hit adds one knockback level (strength 0.5 more than the base).
- **Sweep**: a charged sword hit while standing on the ground and not sprinting also damages
  every other living entity near the target (target box grown 1 x 0.25 x 1, within 3 of the
  attacker). That can include a player. The bot therefore never swings a sword while any
  living entity other than the four allowed mobs is near the target; it also never attacks
  anything that is not a zombie, skeleton, creeper or spider.

## Shield
Raised with use_item on the off hand and lowered with player_action "release use item"
(status 5). It blocks only after 5 ticks. It blocks a source when the horizontal vector from the
source to the player opposes the player's head direction: the front half circle. Arrows with
piercing pass. A blocked melee attacker is pushed back. While using an item the vanilla client
moves at 20 percent speed and cannot sprint; the bot does the same.

## Knockback on the bot
Taking a hit sends set_entity_motion for the bot's own id (units 1/8000 blocks/tick);
explosions carry a knockback vector in `explode`. The vanilla client applies both, so the bot
moves with that velocity (gravity 0.08, drag 0.98; ground friction 0.546), against collisions.

## Packets used
Clientbound: add_entity 1 (id, uuid, type, xyz f64, pitch, yaw, head, data, velocity i16 x3),
entity_event 31 (i32 id, byte; 3 = death, 30 on self = shield disabled), explode 32,
move_entity_pos 46 / pos_rot 47 (deltas in 1/4096), player_combat_kill 60, remove_entities 66,
set_entity_data 88, set_entity_motion 90, set_health 93, teleport_entity 112.
Serverbound: client_command 9 (0 = respawn), interact 22 (id, action 1 = attack, sneaking),
player_action 36, player_command 37, set_carried_item 47, swing 54, use_item 57
(hand, sequence, yaw, pitch).

## Entity data (index: type)
Serializer ids: 0 byte, 1 varint, 3 float, 7 item stack, 8 boolean, 18 particle list, 21 pose.
- 8 living flags (bit 0 using item), 9 health (float).
- 15 mob flags (bit 2 value 4: aggressive).
- Creeper: 16 swell direction (varint, 1 swelling, -1 calm), 17 charged, 18 ignited.
- Spider: 16 flags (bit 0 climbing). Zombie: 16 baby (faster: speed x1.5).
Only values that differ from the default are sent.

## Armour
Damage taken = d x (1 - min(20, max(def/5, def - 4d/(toughness + 8))) / 25). Full iron has
def 15 and toughness 0.
