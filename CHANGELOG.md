# Changelog

## [Unreleased]

### Survival (planning only)
- Mob drops are planned as hunt tasks instead of hand-work: beef, porkchop, mutton, chicken, rabbit, leather, feather and white wool from passive animals (two of each species are never killed; named animals, babies, pets, villagers, golems and players are never targets); string, bone, gunpowder, spider eye and rotten flesh from monsters only when the run allows it and it is night. The default reserve is now 12 cooked meat and, with a bow, 16 arrows. Food chores: breeding with wheat and a small crop field near water (till, sow, harvest at full age, sow again). Live behaviour is unverified.
- Breaking: `survival` and live `nether portal|cast` refuse to run without `--gather-area` or `--allow-gather-anywhere`.
- More caution around natural-looking builds; guarded live nether actions; resume files are tied to server and goal.
- `build-bot survival-plan <schematic> [--have file]`: offline plan of what to mine, craft and smelt (tools, durability,
  fuel, Nether materials, hand-work and unobtainable items reported). Task graph in docs/SURVIVAL.md.

### Blaze camp (live stage 3a)
- Fixed: the sword was not always in hand when a strike fired (cobblestone or the bow stayed selected). Strikes now need the blaze inside 2.9 blocks eye to hitbox, otherwise the bow (lead and gravity, only along an arc free of the cover, the weakest blaze first). The shield goes up for a tracked fireball about to arrive and stays for 8 ticks; a low blaze within 6.5 blocks is walked up to with the sword (cooldown, never far from the cover). A quiet stall just under the walk-up health is eaten back. `SURVIVAL_DIAG=1` traces Strike, Shoot and Shield (held item, eye distance, height offset) and the blaze flag byte. Stage harness: the in-world check reads the bot's final `carried:` line, since `clear` needs the player online.

### Safety
- Site survey before building: loaded chunks around the footprint (plus 2 blocks) are decoded and checked; blocks in the
  way, non-natural blocks nearby or missing ground stop the build with a bilingual report. `--force` overrides.
- `--rotate 90|180|270` and `--mirror x|z` for `build`, with block states transformed (round-trip tested over all states).
- `build-bot undo <plan> <host:port>`: removes only the blocks the bot placed and that still match, ground only, planned
  top first and checked by the strict simulator; other blocks are never touched.
- `build-bot materials <schematic>`: counts, stacks, shulker boxes.
- Fixed: a refused survey (also with `--fresh`) no longer writes or erases the progress and offset that resume and
  `undo` rely on; another transform or origin is refused while a build is unfinished; `undo` and `run` reject unknown
  options, `undo` refuses a conflicting `--origin` and `--bots` plans and counts the block in flight after an
  interruption; `--bots` accepts 1 to 4; every command has `--help`.
- `--bots N` now runs the site survey (each bot reads its own strip; nothing is placed before all findings are judged)
  and the single-bot `--origin` checks, so it no longer needs `--force`. `undo` still refuses `--bots` plans.
- Fixed in `--bots`: a bot waiting for the others now keeps reading packets (a blocked bot answers no keepalive), and a
  resumed bot standing on the build is no longer sent over open ground to its start cell first.

### Web page
- `build-bot ui`: a page on this computer (127.0.0.1 only): drop a `.schem` / `.litematic` / `.txt` or paste a link,
  3D preview with layer slider (the plan previewer, three.js 0.160.0 vendored, works offline), size, block types,
  warnings and the simulation result, then server address, bot name and one Build button with live progress
  (percent, blocks/s, time left, repairs, log) and a Stop button (stops between steps; Build again resumes).
- Security: loopback only, random per-run token for every request, `Host` and `Origin` checks, strict content
  security policy, size and time limits on uploads and downloads, no shell, fixed file table. Tests attack each.

## [0.2.0] - 2026-11-28

### One command
- `build-bot build <file-or-URL> <host:port> [--name] [--origin] [--lang ko|en] [--dry-run]`: download (http/https,
  32 MB, 60 s), parse, plan, strict simulation, preflight, build and verify. The plan and progress are kept, so
  running the same command again resumes.
- Preflight advice in English and Korean: cannot connect, online mode, unsupported version (detected with a status
  ping), not in creative mode (read from the login and game event packets), refused login and kick reasons.
- `build.bat` for Windows (the program asks the questions; typed text never reaches the command interpreter).
- Release archives for Windows and Linux.
- Pinging and logging in now time out instead of waiting for ever.

### Changed
- `slice`: inside a band of 4 layers of an 8x8 tile, blocks are no longer placed layer by layer, so one standing spot
  serves several layers (22,481-block factory live: 4,646 s to 2,822 s, exact). If this order cannot be completed,
  the slicer plans again with the previous layer-by-layer order.
- `run` compares every step and every reported block change with the exact planned state (once the server acknowledged the
  clicks) and repairs wrong, missing and stray blocks at once; checkpoints audit all known positions. It used to only
  check at checkpoints that placed blocks were not air.
- Jumps take 6 ticks instead of 8 (drifting while rising); `slice` shortens every walk. `est_seconds` models the executor
  and `est_move_seconds` is new.

### Fixed
- `run`: after a checkpoint repair or on resume the way back may use temporary scaffold (it used to only walk).
- `slice`: a slab is no longer clicked onto an equal slab (that made a double slab); `simulate` rejects such clicks.
- `run --refit x,y,z;...` breaks and re-places listed plan positions.

### Added
- Minecraft 1.20.4, 1.21.4 and 26.3 besides 1.21 / 1.21.1: packet ids, items and block states are generated from each
  server's data reports (`tools/re/gen_tables.py`); differing packet layouts are selected per version.
- `tools/re/fetch.ps1` verifies SHA-1 and handles releases without mappings (26.x).
- Block-state support: stairs `facing`/`half`, slabs `type` (incl. double), log/pillar `axis`,
  and `facing` for doors, fence gates, beds, furnaces, chests and similar (`placement.rs`).
  States are read from `.schem`, `.litematic` (palette `Properties`) and the text format (`oak_stairs[facing=east]`).
- Anchored build order (`Schematic::plan_order`): overhangs are built from neighbours; unplaceable floating blocks are reported.
- `--resume` / `--progress-file`: continue an interrupted build at the same origin.
- `--rate N` placements per second; `--version V` with a version table (`version.rs`).
- `--lang en|ko` and `BUILDBOT_LANG`; the CLI is English by default (Korean locale auto-detected).
- `.litematic` is now reachable from the CLI (the parser existed but was not wired in).
- `blueprints/stair-tower.txt` showcasing block states; `docs/stair-tower.png`.
- `--dry-run` reports which block states will be reproduced exactly and which fall back to the default.
- CI: `clippy -D warnings` and a bilingual `--dry-run` smoke test.

- Collision-aware walking (`path.rs` BFS): the bot routes around its own structure; `walk_to` gives up after ~1 s without progress instead of ~80 s.
- `blueprints/state-lab.txt` (top-half stairs, horizontal logs, furnace, chest, door).
- Verified live on vanilla 1.21.1 (RCON block queries): stair-tower 51/51, state-lab 26 + door half, `--resume`.

### Changed
- README is now English-first; the Korean version moved to `README.ko.md`.
- Source comments, blueprints, CHANGELOG and CONTRIBUTING are in English.
- `PlayClient::place_block` replaced by `PlayClient::place(pos, item, &Plan)`.
- `proto::handshake` takes the protocol number; `login_offline_v` announces an explicit one.

### Fixed
- Remaining clippy warnings.
- `preview.py` strips block-state brackets and colours stairs/slabs like their base material.

## Earlier (untagged)

- `.litematic` parser (multi-region, bit-packed palette), `--dry-run` ASCII layer map with floating-block warnings,
  `--delay-ms`, stdlib-only `tools/preview.py`.

## 0.1.0

- Hand-written 1.21.1 (767) protocol: handshake, login, Configuration, Play.
- `.schem` (Sponge v2/v3) and direct-URL builds, 1333 block types.
- Ground-walking builds with no anti-cheat kicks.
