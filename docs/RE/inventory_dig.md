# Survival actions on 1.21.1 (protocol 767): wire layouts and server rules

Notes in our own words from the decompiled 1.21.1 server and its data generator reports. They
back `crates/mc-bot/src/survival/act/`. Other releases are not covered yet.

## Item stacks
`count VarInt`; 0 or less is an empty slot. Otherwise `item id VarInt`, then a component patch:
`added VarInt`, `removed VarInt`, `added` times (`component type VarInt`, value), `removed`
times (`component type VarInt`). Component values have no length prefix, so a reader must know
every added type to get past it. The bot decodes the simple ones (damage is type 3, a VarInt)
and counts a packet as unreadable on anything else instead of guessing.

## Windows
| Window | Slots |
|---|---|
| player (id 0) | 0 result, 1-4 grid, 5-8 armour, 9-35 main, 36-44 hotbar, 45 off hand |
| crafting table (menu 12) | 0 result, 1-9 grid, 10-36 main, 37-45 hotbar |
| furnace (menu 14) | 0 input, 1 fuel, 2 output, 3-29 main, 30-38 hotbar |

Clientbound: `open_screen` (window VarInt, menu VarInt, title), `container_set_content` (window
u8, state VarInt, stack list, cursor stack), `container_set_slot` (window i8, state VarInt, slot
i16, stack; window -1 slot -1 is the cursor, window -2 is a player inventory index),
`container_set_data` (window u8, index i16, value i16; furnace: burn left, burn total, cook
progress, cook total), `set_carried_item` (i8).

## Clicks
`container_click`: window u8, state VarInt, slot i16, button u8, click type VarInt, changed
slots (count, then slot i16 + stack), cursor stack. Types: 0 pickup (button 0 left, 1 right),
1 shift-move, 2 swap with a hotbar slot given as the button.

The server performs the click whatever the packet claims. The claimed slots and cursor only
update its idea of what the client shows; it then sends every slot and the cursor that differ
from that idea. If the state id is not its latest, it sends the whole window instead. The bot
claims no changed slots and a cursor holding an item that cannot be obtained, so each click is
answered with the changed slots followed by the real cursor. That answer is the acknowledgement.

Clicks are ignored when the window id is not the open one or the container is out of reach.
Closing a window (`container_close`, u8) returns grid and cursor items to the inventory.

## Digging
`player_action`: status VarInt (0 start, 1 abort, 2 stop), position, face u8, sequence VarInt.

Progress per tick = speed / hardness / D, with D = 30 if the block drops with the held item and
100 if not. Speed is the tool's rule for that block (1.0 otherwise), times 0.2 with the eyes in
water, divided by 5 when the last movement packet said "not on ground". Enchantments, haste and
mining fatigue also apply on the server; the bot has none of them and does not model them.

* On start the server breaks the block at once if one tick of progress reaches 1.
* On stop it breaks it if progress x (elapsed server ticks + 1) >= 0.7.
* An earlier stop is not refused: the block breaks later, when progress reaches 1.
* Reach: eye to the nearest point of the block box under 4.5 + 1.0. The server does not check
  line of sight; the bot does, and limits itself to 4.5.

The bot sends stop after `ceil(1 / progress)` ticks plus one, like the vanilla client, which is
well above the 70% line even if a server tick is late. It then waits for the block update.
Hardness and the needs-a-tool flag come from the block registrations; tool rules, stack sizes,
durability and food values from `reports/items.json`; tags from the data reports
(`tools/re/gen_survival_act.py`).

## Picking up drops
A block drop cannot be taken for 10 ticks. A player takes items touching its box grown by 1.0
sideways and 0.5 up and down. `take_item_entity` (item entity, collector, amount, all VarInt)
announces it. Drops are followed through `add_entity` (type 58), `set_entity_data` (index 8,
serializer 7 is the stack), `move_entity_pos(_rot)` (deltas in 1/4096), `teleport_entity` and
`remove_entities`.

## Placing, opening, eating
`use_item_on` is the same packet as in creative building (docs/RE/placement.md); in survival
the held stack shrinks. Right-clicking a crafting table or furnace opens it unless the player
sneaks with an item in hand, so the bot sneaks when it places against one.

`use_item`: hand VarInt, sequence VarInt, yaw f32, pitch f32. Food is consumed by the server
32 ticks later if the same stack stays selected; nothing else needs to be sent. Hunger arrives
in `set_health` (health f32, food VarInt, saturation f32). Eating needs food below 20.

## What the bot refuses (`act/safety.rs`)
* Digging: a fall of more than 3, a fall into water or lava or onto fire, magma or cactus or into
  an unloaded chunk, a block touching lava, a falling block over its head, no face in sight.
  Checked before the start and on every tick of the dig.
* Gathering: only natural blocks; nothing in `Hands::protected` or placed by the bot
  (`Hands::placed`), nothing within one block of a crafted block, nothing carrying sand or gravel,
  nothing touching a liquid.
* Smelting: after a failure or a timeout (`Hands::smelt_limit`) the input, the output and the bot's
  own fuel are taken back; a full inventory is an error before and after.

## Using the layer (`survival::act::Hands`)
Every call blocks until the server confirmed the result, and returns an error otherwise.

| Call | Does |
|---|---|
| `Hands::join(addr, host, port, name)` | join (1.21.1 only), read inventory and health, land |
| `gather(blocks, drop, target)` | mine until the inventory holds `target` of `drop` |
| `mine(pos)` / `dig_block(pos)` | walk up and break / break from where the bot stands |
| `collect(item_ids, radius, limit)` | walk to drops and pick them up |
| `equip(name)`, `equip_for(block)`, `select(0..9)` | hold something |
| `place_block(item, at)`, `place_nearby(item)` | place from the inventory |
| `craft_inventory(pattern, output, times)` | 2x2 crafting |
| `craft_table(table_pos, pattern, output, times)` | 3x3 crafting |
| `smelt(furnace_pos, Smelt { .. })` | load, wait, take the output |
| `eat()`, `eat_if_hungry(threshold)` | eat carried food |
| `walk_to_goal(goal)`, `approach(pos)`, `find_blocks(names, radius, limit)`, `settle()` | ground movement |
| `pump()`, `tick()`, `idle(dur)`, `wait(limit, done)` | keep the connection served |

State: `inv` (slots, cursor, open window), `drops`, `vitals`, `picked_up`, and `client` (the
shared `PlayClient`). Call `pump`/`tick`/`idle` rather than the client's own, or call `apply()`
afterwards, so the survival state stays current. A long idle loop elsewhere must keep pumping.

## Live check (vanilla 1.21.1, flat test world, 2026-11-28)
`examples/survival_hands.rs`, two runs, each from an empty inventory: logs by hand, planks,
sticks, crafting table (made and placed), wooden pickaxe, 13 cobblestone, stone pickaxe,
furnace (made and placed), 2 stone smelted with planks. All steps passed; the only position
packets from the server were the join and landing ones. The first run's inventory matched
`data get entity` (counts and tool damage) and both placed blocks passed `execute if block`.
Eating bread was checked separately on easy, with the bread and a hunger effect given over RCON
(food 15 to 20). Trees and a stone mound were put there over RCON.

Not covered: natural terrain, digging down or staircases, water, other players changing blocks,
items with components the bot cannot decode, releases other than 1.21.1.
