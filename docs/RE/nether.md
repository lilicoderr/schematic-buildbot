# Nether: server rules (1.21.1, protocol 767)

Notes in our own words from the decompiled 1.21.1 server and its data generator reports (read
only; no Mojang code is committed). They back `crates/mc-bot/src/survival/nether/`.
Other releases are not covered. None of the bot's nether behaviour has been run live yet.

## Portal frame
* The block that counts as frame is obsidian only (crying obsidian does not). Inside size: width
  2 to 21, height 3 to 21. The bot builds the smallest, 2x3. Corners are not checked.
* "Empty" inside the frame: air, fire or portal blocks. Anything else blocks it.
* Fire placed in the Overworld or Nether looks for an empty valid shape (X axis first, then Z)
  and fills it with `nether_portal`. Not in the End.
* Flint and steel: `use_item_on` places fire in the cell next to the clicked face if it is air
  and fire could stay there or it completes a portal. It costs 1 durability.
* A portal block disappears when its frame is broken.

## Going through
* A player is "in the portal" when a movement made them overlap a portal block. The check runs
  while a movement packet is handled, and the counter loses 4 for each tick without it, so the
  bot sends its position every tick while it waits.
* Delay: game rule `playersNetherPortalDefaultDelay` (80 ticks); invulnerable players use
  `playersNetherPortalCreativeDelay`.
* Cooldown for players: 10 ticks. Standing in a portal while on cooldown re-arms it, so after
  arriving the bot must step out before it can go back.
* The server then sends `respawn` (id 71), difficulty and other state, and a `player_position`
  teleport. Confirming that teleport (already done by `PlayClient`) ends the change; until then
  the player is invulnerable. 1.21.1 has no "player loaded" packet.
* Everything cached about the old world must be dropped: loaded chunks, entities, open window.
  The bot handles one packet at a time while a change can happen, so no new chunk is dropped.

## Packet layouts
* Spawn info (shared): dimension type id VarInt, dimension key string, hashed seed i64, game
  mode u8, previous game mode i8, debug bool, flat bool, optional death location (dimension
  string, position), portal cooldown VarInt.
* `respawn`: spawn info, then a "data kept" byte.
* `login` (id 43): entity id i32, hardcore bool, dimension key list, max players VarInt, view
  distance VarInt, simulation distance VarInt, 3 bools, spawn info, 1 bool.

## Exit portal
The position is scaled horizontally (Overworld to Nether divides by 8, back multiplies by 8).
The closest existing portal in a square of half width 16 (arriving in the Nether) or 128
(arriving in the Overworld) is used; otherwise the server builds one nearby. So the portal the
bot returns through need not be the one it came from (`memory.rs` records what really happened).

## Lava and water
* A lava source with water above it or beside it becomes obsidian; flowing lava becomes
  cobblestone. Water below does not count. Lava flowing down onto water makes stone.
* Lava spreads sideways 3 blocks in the Overworld and 7 in the Nether, one block per 30 ticks
  (Nether: 10). Falling starts the distance again. `lava_reach` is a superset of this.
* Water emptied from a bucket evaporates in the Nether: casting is Overworld only.
* Buckets use `use_item`: the server casts its own ray from the player's look direction. An empty
  bucket stops at the first fluid source; a full one stops at the first block and empties into
  the cell on the clicked side. Only a source (`level` 0) can be picked up.

## The bot's safety rules (our choices, not server rules)
Standing: full solid floor (not magma), no lava within one block sideways from floor level to one
above the head, no neighbouring drop above 3 blocks or into a fluid, no loose floor over a hole,
unknown chunks are unsafe. Digging: never next to a fluid or under sand or gravel; obsidian only
with solid ground below. Gathering also follows the survival loop's refusal rules (protected cells, only natural blocks,
nothing next to a build) and leaves portals alone. Routes step down at most 2. Bridges: sneaking, deck plus a curb and a
rail on both sides before each step, at most 32 blocks, never with lava at deck level or higher.
Rails do not protect against ghast knockback over the front end, fire or mobs.

## Guards of the live commands

`portal` and `cast` need `--gather-area x1,z1,x2,z2` or `--allow-gather-anywhere` (may damage builds);
`--protect` areas are never dug or placed in. Walks are re-checked step by step, and before steps,
digs and lava pours the combat guard runs and the job stops on fire, lava beside the bot, damage or
health of 12 or less. A failed cast takes the lava back or covers it and walks away; if it cannot,
the error says so. Temporary blocks are dug only if the bot placed them and they are unchanged.
Still never run against a real server.
