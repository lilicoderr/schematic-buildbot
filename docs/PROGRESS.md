# Progress notes (resume file)

## State (all on master, builds, tests and clippy green)

Done
* Ground-only navigation with lookahead standing-cell choice (`nav.rs`), scaffold pillars (jump-place up,
  break down) and escape pillars for walled-in spots (`scaffold.rs`, `Site`, `Mover` trait).
* Live-build timing breakdown (walk / pillar / search per 100 blocks) in `build-bot`.
* Windows timed-out read (os error 997) no longer kills the connection.
* Slicer pipeline, offline: `build-bot slice <schem> -o plan.bbplan` (`slice.rs`, `support.rs`, `slice_stats.rs`),
  `build-bot simulate plan.bbplan <schem>` (`sim.rs`, independent legality checker, tests in `sim_tests.rs`).
  Plan format: `docs/PLAN_FORMAT.md`, code `plan.rs` / `plan_parse.rs`. Steps: MOVE PILLAR SUPPORT PLACE AUTO BREAK CHECKPOINT.
* Slicing refuses to write a plan that fails simulation. Small factory slices in ~2 s.

Measured on the live test server (before the slicer, live planner): small factory 2098/2408 placed, 14m55s (2.3 blocks/s),
throughput decays as the structure grows (walking dominates: 810 s moving vs 66 s placing), no kicks.
(The earlier 2395/2408 result used the removed fly mode.) Small-factory slice result: 2093 placements, 315 unreachable.

Next
1. `build-bot run plan.bbplan host:port`: replay steps with `PlayClient` (translate plan coords by spawn - plan start),
   confirm each PLACE through `BlockLog`, resync at CHECKPOINT, resume by step index, `--verify` diff report.
2. Cut `unreachable` (315 of 2408): taller/limited pillars, better support chains, check what really blocks them.
3. Determinism test (same input, byte-identical plan) and fuzz tests on random small schematics (slice must always simulate clean).
4. RE phase (owner request): decompile vanilla 1.21.1 to read reach, placement validation, movement checks. See below.
   Then replace guessed constants (REACH 4.5 centre distance, CLICK_REACH 5.0 box distance, jump/drop rules) and write docs/RE/*.md, docs/PHYSICS.md.
5. Large factory (22k blocks) through slice -> simulate -> run, then screenshots (see viewer notes) and README (en + ko) sections.

## Reverse-engineering cache (outside the repo)

`%LOCALAPPDATA%\mc-re-cache\1.21.1\` holds server.jar, server_mappings.txt (official Mojang mappings), version.json,
`x\META-INF\versions\1.21.1\server-1.21.1.jar` (the inner server jar). `%LOCALAPPDATA%\mc-re-cache\tools\` holds
tiny-remapper-fat.jar and vineflower.jar. Scripts: `tools/re/fetch.ps1`, `tools/re/mojmap_to_tiny.py`, `tools/re/README.md`.
Not yet run (the agent session's permission policy refused to execute the downloaded jars): converting mappings, remapping,
decompiling, and `java -DbundlerMainClass=net.minecraft.data.Main -jar server.jar --reports --server --output reports`.
A maintainer must run steps 3 to 6 of `tools/re/README.md`, or allow them. Nothing from the cache is ever committed.

## Test server

Folder: `C:\Temp\claude\aff4454cecae1ca7\aded79c3-5b9a-4eb2-a535-c60305393385\scratchpad\mcserver` (may be gone after a reboot;
otherwise recreate: vanilla 1.21.1 server.jar from the cache, eula=true, online-mode=false, gamemode=creative, port 25566,
rcon 25576 with a local random password in server.properties only, spawn-protection=0, view-distance 6).
`generator-settings` was changed to a tall flat world (bedrock 1, dirt 127, grass 1: ground near y=65) because
prismarine-viewer cannot render negative Y. The server was stopped gracefully via RCON. Never touch port 25565.
Start: `java -Xmx3G -jar server.jar nogui` in that folder. Reset world: delete `world\`.

## Screenshots (not done)

`tools/viewer/capture.js` (mineflayer spectator + prismarine-viewer + playwright-core). Needs `npm install` in tools/viewer,
env `RCON_PASSWORD`. Finding: prismarine-viewer 1.33 renders nothing for worlds with negative Y (no minY support), hence the tall flat world.
Untested on the tall world yet. No images were produced or faked.


## Update (after the RE docs)

Done since: real reach rule (eye to block box; click support <= 5.0, target box <= 4.5), usable blocks never clicked,
client_information + chunk batch replies, NBT disconnect reasons, teleport relative bits, `run` command with checkpoint repair,
determinism and fuzz tests, bridges and escape pillars, pillar height capped at 4 so every scaffold block stays breakable.

Live results (vanilla 1.21.1, tall flat world, small factory 2408 blocks, plan from `slice`, `run --verify`):
* old client, old plan: 2408/2408 confirmed, 950 s (2.5 blocks/s), 0 kicks, 0 re-placed.
* fixed client, new plan: 2408/2408 confirmed, 748 s (3.2 blocks/s), 0 kicks, 0 re-placed. Throughput per 100 placements:
  9.6 12.4 7.7 10.7 7.7 7.2 3.2 2.8 3.5 3.3 8.1 4.1 2.5 1.3 1.4 1.6 2.2 3.3 3.1 2.4 3.0 2.3 5.1 5.8 (not steady: the middle layers need
  many bridges/pillars).
* Only block counts are checked against the server; exact block-state ids are not compared.

Large factory (22k): `slice` takes 12+ minutes (BFS fallback radius 160) and has not produced a clean plan yet; see the last
commit for the state. Not run live. Screenshots not done (prismarine-viewer cannot render negative Y; tall flat world configured).


## Update 2026-11-28: live pipeline (lead builder)

Work is now split across agents (planner speed, block states, tables, viewer, review). This section covers the live pipeline.

Live, small factory (2408 blocks), local vanilla 1.21.1 (2 GB heap), `slice` then `run --verify`:

| run | code | time | blocks/s | re-placed | missing | state diffs | kicks |
|---|---|---|---|---|---|---|---|
| run4 | continuous walking + sprint, before the review fixes | 722 s | 3.3 | 91 (after a 9.9 s server stall) | 0 | 1 | 0 |
| run5 | after review fixes 5704486/ef54a94 (independent checker) | 635 s | 3.8 | 0 | 0 | 1 (RCON check) | 0 |
| run6 | + place-everything-in-reach batching (7c6ab4d) | 567 s | 4.2 | 0 | 0 | 1 (built-in diff) | 0 |

The one differing state is a log placed with no side face to click yet (`stripped_dark_oak_log[axis=z]` became y);
`slice` lists it as a fallback instead of claiming an exact result. The run4 stall: the log shows "Can't keep up,
9883 ms behind", then "moved too quickly" (queued moves add up). `run` now walks back and re-places right after any
server teleport (covered by `tests/run_mock.rs`; no live teleport happened in run5/run6).

Target of 5 blocks/s is NOT reached. 502 of 567 s are movement (2366 moves, many jumps in the machine layers) and the
curve is not flat: about 19 blocks/s on the first layers, 2 to 5 in the middle. Next lever: a better in-layer tour and
standing-cell choice; sprint is already at vanilla speed.

Large factory: NOT run live. At 7c6ab4d `slice` gives up at a 90 s limit in the deferred-block phase
(22439 placed so far); planner work continues. Screenshots belong to the viewer work.

`run` options: sprint by default (`--walk` disables), `--delay-ms` (default 10), `--resume` (progress file next to the
plan; unit-tested only, not exercised live), `--verify`. Temporary supports are confirmed by block update.
Test server: `scratchpad\mcserver` as above, `-Xmx2G`, below-normal priority; stopped via RCON after run6.


## Update 2026-11-28: large factory built live (3 sessions)

Plan `factory-large` (70,794 steps, 22,481 blocks), vanilla 1.21.1, 2 GB. Session 1: 06:49:09 to 08:00:36, 15,250 placed,
aborted with "repair: cannot get back to the planned position on the ground". Session 2: 08:19:15 to 09:08:56, 7,231
placed, all steps done. Session 3: 09:10:29 to 09:11:38, refit of 6 blocks. Active 7,338 s, 3.1 blocks/s, 0 kicks,
13 blocks re-placed by checkpoint repair, 2 resumes. `verify_rcon.py`: 22,475/22,481 (4 copper aged to exposed_copper,
2 declared log-axis fallbacks); 721,018 non-schematic cells around the build all air.

Causes and fixes
* Slab merge (planner): the `plan_clicks` fallback could click the top of an equal bottom slab. Server: lower slab becomes
  double, target stays air. This, not the spectator "Viewer" that joined 07:57:11 to 07:57:43, explains checkpoint 60:
  the missing blocks were plan steps 40840, 40841, 40880 (and 41007 at checkpoint 61). Fixed in `slice.rs`; `simulate`
  rejects it (`sim_rules::slab_merges`, not in `sim::apply` so old plans still replay). Test `tests/slab_stack.rs`.
* Way back: repair ended on the ground, the planned feet cell was on a bridge about 18 blocks up, `return_to` only walked.
  Now `Site::go_to` searches with scaffold in the current world (`way_back.rs`, mock-mover tests); extra blocks are kept in
  `<progress>.extras`, broken before a step needs the cell, and removed at the end (`extras.rs`).
* Cascade: the cell a merge left empty took the next sea lantern (its click support was air); the checkpoint only checks
  "not air", so three slab/lantern pairs stayed swapped until the final diff. `--refit x,y,z;...` (plan coordinates)
  fixed them (`refit.rs`). Session 2 first used it for the 9 slabs the merges had doubled (old one-pass version).
  Session 3 needed a progress file written by hand at the last step, because a finished run removes it.

Open: checkpoint 11 re-placed 4 blocks (cause unknown; positions were not logged then). Checkpoint repair should also treat
a wrong block type, not only air, as missing. The fixed planner has not been run live. Throughput is still walking-bound
(session 2: 2,439 s of 2,981 s moving). Renders in `docs/live-factory/` come from `tools/viewer/capture.js` (prismarine-viewer,
spectator, after the build); the "Screenshots (not done)" and "Large factory: NOT run live" notes above are out of date.
The test server was stopped via RCON afterwards.


## Update 2026-11-28 (later): exact-state checks, movement, one clean large-factory run

Newest state; older "open" notes above that concern these points are done.

* `run` (`audit.rs`, `ledger.rs`, `refit.rs`, `exec_repair::heal`): expected state = plan state with stair shape /
  connections / lone chest half recomputed from the blocks standing now. A position is judged when `block_changed_ack`
  (new packet id `cb_play_block_changed_ack`) covers the clicks sent before it was marked (3 s fallback if a server never
  acks, 30 s otherwise). Wrong = missing, other block, stray inside the plan box +2, or a placement-controlled property
  not declared as fallback; other differences are only reported. Max 3 repairs per position. Tests:
  `tests/exact_states_mock.rs` (wrong block, slab merge, neighbour change, stray), `tests/run_mock.rs`, shared `tests/mock`.
* Checkpoint 11 of the old run (4 re-places): segment 11 is 250 plain `gray_concrete`, no slab merge, no server lag or
  movement warning in the server log. Replaying the old plan up to CHECKPOINT 11 on a fresh server with the new build:
  2750/2750, 0 repairs, 0 diffs. NOT reproduced, cause unknown (old logs have no positions). One unproven candidate: the
  old code judged after a fixed 300 ms without waiting for the server; the new one waits for the ack and logs positions.
* Movement (offline, large factory): 32,405 -> 32,321 moves; estimated walking 6,542 s (old 8-tick jumps) -> 6,177 s,
  mostly from 6-tick jumps (`motion::jump_ticks`) over 3,494 jumps; `shorten.rs` saves 84 moves. Scaffold unchanged
  (1,030 pillars, 7,918 breaks). Limits in `tests/slice_scaling.rs`. Tried and rejected (more moves, or scaffold left
  standing): strip / hole-avoiding tour, count-all standing score, time-weighted standing search, other LOOKAHEAD,
  WINDOW, SLACK, TIDY_BELOW, band height and bridge / pillar costs. A real gain needs less scaffold: 7,056 moves lead to
  a BREAK and 4,607 to a SUPPORT; the cleanup is fragile when parameters change.
* Live, small factory with this build: 2408/2408, 539 s (was 567 s), 0 re-placed, 0 kicks, 1 diff (declared fallback).
* Live, large factory, ONE run from an empty world, no resume, no viewer: 10:13:48 to 12:08:46, 22,481/22,481, 6,898 s,
  3.3 blocks/s, walking 6,076 s, 0 kicks, 2 repairs (aged copper), no "moved too quickly" or "Can't keep up" in the
  server log. `verify_rcon.py`: 22,479/22,481 (2 declared log-axis fallbacks), 37/37 copper unaged at check time, 721,018
  cells around the build all air. World origin 7 65 -5. Log: `scratchpad/large/run4.log` (outside the repo). The test
  server was stopped via RCON.



## Update 2026-11-28: tile-and-band build order (upper-layer walking)

Measured first (old plan, large factory; walking attributed to the layer being built): of about 6,180 s walking,
4,370 s went into getting to the next block (23,123 moves) and 1,810 s into cleanup (9,191 moves). Scaffold was mostly
bridges, not pillars: 6,720 bridge blocks against 1,030 pillars. Layers 8 to 30 had roughly 300 to 1,050 blocks each,
in far-apart structures (the two roof slopes, trusses, stacks), but cost 480 to 1,100 approach moves per layer, so whole
layers meant crossing between structures high up on every layer. Over the whole build: 5,341 standing spots.

Change (`tour.rs`): finish a band of 4 layers inside one 16x16 tile before the next tile; scaffold more than 1 layer
below a new band is taken down (`TIDY_BELOW`). In `slice.rs`, a block with no standing spot or support chain is now
deferred to the last pass instead of being declared unreachable at once.

| large factory, offline | before | after |
|---|---|---|
| moves | 32,321 | 21,197 |
| estimated walking | 6,177 s | 4,058 s |
| estimated total | 6,993 s | 4,721 s (-32%) |
| standing spots | 5,341 | 4,006 |
| bridge blocks / pillars / breaks (all) | 6,720 / 1,030 / 7,918 | 4,630 / 693 / 5,498 |
| cleanup moves | 9,198 | 5,782 |

Simulation clean, unreachable 0, no scaffold left, two plans byte-identical, 6 declared log-axis fallbacks (the old order had
2; an earlier note here said 2).
Small factory offline: 547 -> 468 s (-14%; moves 2,289 -> 1,968, breaks 512 -> 277).
Small factory LIVE (vanilla 1.21.1, empty world): 539 s -> 464 s (-14%, 5.2 blocks/s), 2408/2408, 0 re-placed, 0 kicks,
no movement warnings; `verify_rcon.py` 2407/2408 (the declared log), 83,496 cells around it all air. The large factory
was NOT run live with this order.

Cleanup is still parameter-sensitive: several other band / tile sizes ended with scaffold that could not be removed
(the slicer then refuses the plan; in one case the leftovers appeared to be inside a closed room, not proven). On the
large factory, 4/16 with TIDY_BELOW 0, 1 or 2, and 5/16 and 4/14 with TIDY_BELOW 1, planned fully (estimates 4,649 to
4,921 s). A schematic that hits this needs a
cleanup that takes scaffold out before a room closes. The test server was stopped via RCON.


## Update 2026-11-28: large factory live with the tile-and-band order

Code e8bb08d, vanilla 1.21.1, 2 GB, fresh world, ONE run, no resume, no viewer: 12:50:15 to 14:08:20, 54,764 steps.

| large factory, live | previous clean run | tile-and-band |
|---|---|---|
| time | 6,898 s | 4,685 s (-32%) |
| blocks/s | 3.3 | 4.8 |
| moves / walking | 32,321 / 6,076 s | 21,197 / 4,000 s |
| pillar / support / place / break | 198 / 103 / 339 / 144 s | 131 / 72 / 340 / 93 s |
| repairs / kicks / resumes | 2 / 0 / 0 | 1 / 0 / 0 |
| exact states (`verify_rcon.py`) | 22,479 / 22,481 | 22,475 / 22,481 |

Offline estimate was 4,721 s total, 4,058 s walking. 22,481 placed, 0 refused, 0 missing. The one repair was a copper block
aged to exposed_copper (plan 92,73,21); the way back added 4 blocks of extra scaffold, all taken down at the end. No
"moved too quickly" / "moved wrongly" / "Can't keep up" in the server log. 721,018 non-schematic cells around the build all
air; 37/37 copper unaged at check time. World origin 10 65 -2. All 6 differing states are the 6 log-axis fallbacks that
`slice` declares (4 more than the old order). No new renders: same schematic, `docs/live-factory/` still represents it.
Log: `scratchpad/large/tile/run.log` (outside the repo). The test server was stopped via RCON.

Open: get the 4 extra log-axis fallbacks back (place those logs while a side face of the right axis exists); 5 blocks/s is
not reached on the large factory.


## Update 2026-11-28: no more default-state fallbacks

All 7 fallbacks (6 large, 1 small) were pillar-block axes with no clickable face of that axis at placement time (some
had no neighbour yet, others had one that could not be clicked from the standing cell). `support::aim` now clicks a
standing block (scaffold included) or places a temporary support chain ending exactly in the needed neighbour cell,
removed right after (ordinary SUPPORT / BREAK steps, so the strict simulator checks them). `slice.rs` tries up to
`AIM_TRIES` other standing cells before deferring. Deferring alone was tried first and rejected: the large estimate
rose to 4,878 s (21,882 moves). `refit.rs` (live repair) uses the same helper; that path was not triggered live.

| offline, before -> after | large | small |
|---|---|---|
| default-state fallbacks | 6 -> 0 | 1 -> 0 |
| moves | 21,197 -> 21,197 | 1,968 -> 1,968 |
| estimated walking | 4,058 -> 4,058 s | 413 -> 413 s |
| estimated total | 4,721 -> 4,721 s | 468 -> 468 s |
| scaffold breaks | 5,498 -> 5,506 | 277 -> 279 |

All six repo blueprints: unreachable 0, fallbacks 0, strict simulation passes (`tests/exact_axes.rs`, also a lone
x / z log on the ground and on a pillar; the large one runs only with `--release`). Large and small plans are
deterministic. Small factory LIVE (vanilla 1.21.1, empty world): 464 s, 2408/2408, 0 re-placed, 0 kicks, no movement
warnings; `verify_rcon.py` 2408/2408 exact, 83,496 cells around it all air. World origin 3 65 8. Log:
`scratchpad/axisfix/small-run.log` (outside the repo). The test server was stopped via RCON. The large factory was NOT
rebuilt live. This closes the "4 extra log-axis fallbacks" item above.


## Update 2026-11-28: large factory live, exact (22,481 / 22,481)

Newest state. Code df859e8 (planner of 48ee50e, no code change in this update; CI for df859e8 green). Vanilla 1.21.1,
2 GB, below-normal priority, test world deleted first, ONE run of `run large.bbplan 127.0.0.1:25566 --verify`, no
resume, no viewer: 14:34:20 to 15:51:46, 54,780 steps.

* 22,481 placed, 0 refused, 0 missing, 4,646 s (4.8 blocks/s), 21,197 moves, walking 3,979 s (offline estimate 4,721 /
  4,058 s), pillar / support / place / break 130 / 72 / 339 / 93 s. 0 kicks, all 90 checkpoints 0 re-placed, no
  extra scaffold, no resync, 0 "server-reported states differ". No "moved too quickly" / "moved wrongly" /
  "Can't keep up" in the test server log.
* `verify_rcon.py`: 22,481 / 22,481 exact. Surroundings: 721,018 non-schematic cells, 0 not air (box from y=65 up, so
  the ground below is not checked). Copper: 37 / 37 `copper_block`. World origin -3 65 -8.
* The scratch wrapper crashed when it read the verifier's output (piped Python prints the Korean user path in cp949, read
  as UTF-8) and stopped the test server. The server was restarted on the saved world (no reset, no bot) and checked
  about a minute after the build, with `PYTHONIOENCODING=utf-8`.
* Gamerules unchanged (`randomTickSpeed` 3). Copper: the checks treat an aged block as a wrong block and place it again
  (seen in earlier runs; this run had none to repair). Copper judged at the final audit can still age afterwards, so
  for a repeatable exact check of a test build `randomTickSpeed 0` would be the option; not needed or used here.
* Refit / temporary-aim live repair and `--resume` were not exercised (nothing needed them). No new renders (same
  schematic). Logs (outside the repo): `scratchpad/livefinal/run.log`, `verify.log`. Test server stopped via RCON.

This supersedes the "large factory was NOT rebuilt live" note above. Still open: 5 blocks/s on the large factory; the
unexplained checkpoint 11 re-places of the oldest run (not seen since).


## Update 2026-11-28: 1.20.4, 1.21.4 and 26.3 re-verified with the current planner

Code 7d7ce4c, no code change. All repo blueprints except factory-large, plus the 9-high wall and 3-chest scratch
blueprints: every state exact over RCON on all three, small factory 2408/2408 (466 / 464 / 466 s). Details in
[RE/versions.md](RE/versions.md). No bot bug found. The one failed attempt was the scratch harness: it left
`white-list` out of the 26.3 server.properties, so every login was refused. Logs and harness (outside the repo):
`scratchpad/reverify/`. Test servers on 127.0.0.1:25567 / 25577, one at a time, each stopped via RCON.


## Update 2026-11-28: banded build order, large factory live at 8.0 blocks/s

Newest state. Target was 5.5 blocks/s on the large factory.

Measured on the previous plan: 11,712 of 21,197 moves were level moves leading to a placement, 4,400 led to a BREAK,
4,300 to a SUPPORT / PILLAR. Cause: a band of 4 layers was still finished layer by layer inside each tile, so the bot
walked along the same walls once per layer. Cutting corners in level walks was estimated at only about 95 s and not done.
Walking speed, jumps and the executor are unchanged.

Change (`tour.rs`, `batch.rs`, `slice.rs`): `Order::BANDED` = 8x8 tiles, nearest-neighbour order in 3D inside a tile's
4-layer band, and any block of the oldest pending block's band that is ready and in reach is placed before walking. If
that order fails or leaves blocks out, `slice` plans again with `Order::LAYERED` (the previous order). No repo
blueprint needs the second try; a test plans the small factory with it. In `exact_states_mock.rs` two fault
injection points moved (they depend on the placement order).

| offline, previous -> new | large | small |
|---|---|---|
| moves | 21,197 -> 11,581 | 1,968 -> 876 |
| estimated walking | 4,058 -> 2,244 s | 413 -> 181 s |
| estimated total | 4,721 -> 2,875 s (-39%) | 468 -> 237 s (-49%) |
| scaffold pillars / breaks | 693 / 5,506 -> 631 / 4,901 | 44 / 279 -> 48 / 249 |

All six repo blueprints: strict simulation passes, unreachable 0, default-state fallbacks 0, state mismatches 0. Large
plan sliced twice: byte-identical.

Tried (offline, scratch knobs, not committed): 8x8 tiles with the old layered order alone gave 3,644 s (large). With upward-only batching, band 5
gave 2,856 s, but some of its neighbouring settings and band 6 left scaffold that could not be removed; 4 was kept.
Cleanup is still parameter-sensitive (other failures: standing-score slack 8 and count-all standing score at band 5, band
4 with upward-only batching and TIDY_BELOW 0).

Live (vanilla 1.21.1, 2 GB, below-normal, empty world each time, no viewer, no resume; `--verify`):

| live | previous | new |
|---|---|---|
| small factory | 464 s, 5.2 blocks/s | 235 s, 10.3 blocks/s, 2408/2408 exact |
| large factory | 4,646 s, 4.8 blocks/s | 2,822 s, 8.0 blocks/s, 22,481/22,481 exact |

Both runs: 0 refused, 0 re-placed (all checkpoints), 0 kicks, 0 differing states, no "moved too quickly" / "moved
wrongly" / "Can't keep up" in the server log, `verify_rcon.py` exact right after the build, surroundings all air (83,496
and 721,018 cells). Large: 16:56:42 to 17:43:44, 43,954 steps, move 2,186 s / 11,581, pillar 119 s, support 64 s, place
338 s, break 83 s; 37/37 copper unaged at check time; world origin 3 65 -2. Logs (outside the repo):
`scratchpad/speed/{small,large}/run.log`. Test server stopped via RCON. Not re-run live with this order: 1.20.4, 1.21.4,
26.3. No new renders (same schematic).


## Update 2026-11-28: banded order verified live on 1.20.4, 1.21.4 and 26.3

Code `2d5146e`, same harness and checks as the earlier re-verification (fresh flat server per release, `run --verify`,
then RCON). All three: factory-small 2408/2408 against the schematic (235 / 235 / 236 s), cottage 25/25, stair-tower
51/51, state-lab 27/27, pixel-heart 27/27, 9-high wall 45/45, 3 chests 3/3; direct-mode stair-tower 51/51 (block updates
only). 0 refused, 0 re-placed, 0 missing, 0 kicks, surroundings all air, no movement or lag warning. No bug found. Not
covered: large factory, `--resume`, live repair paths. Logs: `scratchpad/reverify/` (older ones in `prev-7d7ce4c/`). This
supersedes the "not re-run live" line above.


## Update 2026-11-28: one command, release v0.2.0

Newest state. `build-bot build <file-or-URL> <host:port>` (`bin/build_bot/build_*.rs`, `fetch.rs`, `preflight.rs`, `job.rs`),
`build.bat` (`build --ask`), `.github/workflows/release.yml` (on `v*` tags). v0.2.0 assets (Windows zip, Linux tar.gz,
SHA256SUMS) exist; checksums verified and the Windows zip passed a dry run; the Linux binary only ran in the workflow.
Live (vanilla 1.21.1, small factory): `build` from a local http URL, survival detected then switched, bot killed at about
40%, rerun resumed: 2408/2408 exact (`verify_rcon.py`), 83,496 surrounding cells air, 0 kicks; `--origin` with
stair-tower (51/51, bot check). Online mode, unsupported version, cannot connect, refused login: mock tests only
(`tests/build_preflight.rs`). Logs: `scratchpad/buildlive/`. Test server stopped via RCON.
Open: Actions warn that the Node 20 actions (checkout / upload / download-artifact v4) are deprecated.


## Update 2026-11-29: Nether support (`survival/nether/`), NOT live-tested

Done and covered only by synthetic-world tests in CI: standing/digging/route safety, 2x3 portal build and light script
(temporary 3-step staircase), finding broken frames, one-block obsidian casting, lava scooping, railed bridge,
dimension tracking and portal crossing state machine, portal memory, Nether part of the survival plan, structure hints
from a user-given seed (`hints::hints`). Server rules: docs/RE/nether.md.

Not done: casting a frame in place above eye level (`plan_cast` refuses without a safe stand; the way to a portal
without a diamond pickaxe is therefore incomplete), fetching and refilling buckets automatically, searching for lava or
fortresses by walking, mob handling in the Nether (ghasts, piglins, blazes), a CLI command, using it from the gather loop.
The synthetic body does not model movement physics, server reach, fluid ticks or the portal itself.

Live test (disposable 1.21.1 server only: never the owner's server with players, and not while the PC is busy):
1. New folder, vanilla 1.21.1 server, `online-mode=false`, `level-type=flat`, `gamemode=survival`, `difficulty=peaceful`,
   `server-port=25599`. (A flat world is shallow: set generator layers so the ground is at least 5 solid blocks.)
2. Portal round trip: `NETHER_PORT=25599 cargo test --release -p mc-bot nether_live_portal -- --ignored --nocapture`.
   When it prints "give the items now", run in the server console: `give netherbot obsidian 10`,
   `give netherbot cobblestone 10`, `give netherbot flint_and_steel`.
   Pass: the test is ok; no "moved wrongly" or kick in the server log; the frame is lit; `data get entity netherbot
   Dimension` matches each printed step; only the two bottom corner cobblestones remain besides the portal.
   Watch in particular: sideways placement of the two top blocks, the staircase jumps, chunk reload after each
   dimension change, stepping out of the exit portal. In the Nether the exit may be over lava: the bot must then
   stop with "no safe step out", not walk.
3. Casting (fresh position): same command with `nether_live_cast`; give `lava_bucket`, `water_bucket`,
   `cobblestone 8`. Pass: one obsidian in the pit, both buckets back (water full, lava one empty), no damage.
4. Still without a live harness: bridging, lava scooping, Nether gathering and pickup. Test them on a creative-built
   lava ravine before any use; for the bridge confirm the sneaking edge position (0.75 from the block centre) does
   not fall off and that the server accepts the side-face clicks.


## Update 2026-11-29: combat review, simulated crowds, live arena trials

Branch `feat/combat` (`survival/combat/`). Fixed after review, simulation and live runs: stopping short inside the goal
cell (never striking), endless ducking in and out of archer cover, a far creeper hiding the zombies already on the bot,
the creeper wall rule judged from the crowd's centre, an aim ray that could exceed 3.0, a reused entity id keeping its
old kind, standing still while a ring closed (a live death with stone gear), and hits spread over a crowd (now the most
wounded mob of the same kind in reach goes first). CI jobs have `timeout-minutes`.

Bounds: block searches are capped (`field.rs` flood, `deadend.rs` node cap, candidate `take`s), sight sampling stops at
64 blocks, the live fight has a clock and a turn count. `sim_tests.rs` fails above 2,000,000 block lookups in one
decision (5,000,000 aborts it) and has a per-fight watchdog.

Simulation (`sim.rs`, `sim_mobs.rs`, `sim_tests.rs`): 3 and 5 zombies, 2 skeletons (open, pillar), 2 creepers, mixed,
4 sides, 8 around, closed alley. Checked each tick: charge, reach, sight, walking speed, no hazard or water, no height
gain beyond a jump, no chosen route into a dead end. **Simulation is not live proof**: the mobs are simplified.

Live: vanilla 1.21.1, normal difficulty, midnight, RCON-summoned mobs, flat arenas with stone walls, below-normal
priority on a busy PC. Stone = sword, axe, shield; iron adds full armour. Both had food and 32 cobblestone; each trial
starts with instant health and saturation, so the final health shows fast regeneration (read `taken` too).

| when (code) | trials | result |
|---|---|---|
| first fixes: zombie, skeleton, creeper, spider 1v1; 3 and 5 zombies; 2 skeletons; 2 creepers; mixed; 4 around; corridor (stone corridor cut off) | 21 | 20 won; stone died with 4 around |
| ring fix: 4 around ×3, corridor ×3, 6 around ×1 (all stone) | 7 | 7 won |
| ring fix: 5 zombies, 2 skeletons, 2 creepers, mixed, 6 around, both tiers | 10 | 9 won; 1 void (test server froze 16 s) |
| ring fix, no lag: 5 zombies stone | 3 | 2 won, 1 died |
| focus fire: 5 zombies ×5, mixed ×2, 6 around ×2, 3 zombies ×1 (all stone) | 10 | 10 won |

The planks "player build" in the field arena lost no block. The one dead-end entry per corridor run is the start cell
(inside the closed alley; the bot walks out first). Usual slowest decision 2 to 53 ms; outliers up to 619 ms came with
CPU starvation (the test server itself logged "Can't keep up" up to 20 s in the first session). Focus-fire code ran
only stone trials: iron, 1v1s, skeletons, creepers and corridor were not rerun after it.

**Not verified live:** lava, water, cliffs, dark caves, walling in (never triggered), blocked-route recomputation on its
own, breaking sight from several archers behind cover, players or other bystanders near a fight, hard difficulty.

Steps to repeat (only when the owner's server is empty): in an empty folder put the official 1.21.1 `server.jar`,
accept the EULA, set `server-ip=127.0.0.1`, `server-port=25569`, RCON on 25579 with a throwaway password,
`online-mode=false`, `level-type=minecraft:flat`, `difficulty=normal`; start with `-Xmx1G` at below-normal priority.
`cargo build -p mc-bot --example combat_trial`, run it with `127.0.0.1:25569 name --trace`; per trial send over RCON:
kill old entities, build the arena with `/fill`, `/clear`, teleport, instant health, saturation, `/give` the gear, type
`equip`, `/summon` the mobs about 11 blocks off, type `fight 75`; after a death type `recover`. Set `doMobSpawning`,
`doDaylightCycle` to false and `time set midnight`. Still to build: arenas with lava, a cliff, water, a roofed cave, a
sealed pocket with a weak bot (wall-in), skeletons with pillars, and a second player beside the target (no damage to
it). Stop the server with RCON `stop`. Check its log for "Can't keep up" and discard trials hit by a freeze.
## Multi-bot (`--bots 2..4`): survey and `--origin` checks added, NOT verified live

The final multi-bot code has only been tested by CI (unit tests, joint simulator, mock servers in
`tests/multi_mock.rs`). It has not been run against a real server. Code: `crates/mc-bot/src/multi/`.
`undo` refuses `--bots` plans (nothing removed). The unfinished-sibling refusal (other transform or origin) does not
see `--bots` builds.

Live test to run (vanilla 1.21.1 test server above, fresh flat world, op or creative for BuildBot1..4):

1. `build-bot build <cottage or factory-small> 127.0.0.1:25566 --bots 2 --state-dir <empty dir>` without `--force`.
   Expect "site survey: clear", both bots finish; compare with `tools/verify_rcon.py`; surroundings all air.
2. Repeat on a fresh world with `--bots 4`. Watch the server log for kicks, "moved too quickly", "moved wrongly".
3. Run again with `--fresh` over the finished build: it must refuse, place nothing, keep the saved progress files.
4. Put one foreign block in each strip: all must be listed and nothing placed. With `--force` it builds.
5. `--origin x,y,z` with a wrong y, then more than 128 blocks away: both refused. Then a valid one, also with
   `--rotate 90` and `--mirror x`.
6. Kill the process near 40%, run the same command: it resumes without a survey refusal and finishes exactly.
7. A site far enough that planning or waiting takes over 30 s: no bot may time out while waiting for the others.
8. `build-bot undo <state dir>/.../bots2/phase1-bot0.bbplan host:port`: refuses, removes nothing.

## 2026-11-29: survival actions and survival building

**Live-verified** (temporary vanilla 1.21.1 survival server on 127.0.0.1:25567, peaceful, flat test
world; trees, stone and chest contents placed over RCON):
* `survival::act` at d6c1741 (`examples/survival_hands.rs`, two runs from an empty inventory): wood,
  planks, sticks, table, wooden pickaxe, stone, stone pickaxe, furnace, smelting; eating (bread and
  hunger given over RCON).
* `survival-build` at its first version (dc18049): missing-material report (nothing placed); cottage
  25/25, stair-tower 51/51 and a 3x9 wall 27/27 (3 scaffold placed and removed) exact over RCON, no
  extra block in the surrounding box.
* factory-small did **not** finish: two attempts stopped cleanly at step 2329 (no restock before
  leaving the ground; fixed in d75a85b) and 2611 (out of dirt; requirement raised in 25e3086).

**Only tested without a server** (unit tests and mock servers; CI): everything changed by the
safety review (25e3086): dig hazards and line of sight, gather's natural/protected filter, furnace
recovery, own-scaffold-only removal, refusing a foreign resume file, one scaffold item per
placement. The restock rule of d75a85b ran live only once, in the second factory attempt.

**Live checks left for when the owner's server is empty** (one server, nothing else building):
1. `examples/survival_hands.rs` again: gather now filters blocks and breaking needs sight.
2. survival-build cottage, stair-tower and the 3x9 wall again; compare every block over RCON.
3. factory-small to the end. Watch for "cannot see the scaffold ... way back": the new sight rule
   may stop planned breaks that the plan allows by reach alone.
4. Resume: kill survival-build mid-way, run again; then try another blueprint's resume file.
5. Safety: gather beside a plank wall, under gravel, over water and lava; smelt with a furnace
   that cannot finish; a full inventory.
6. One tiny blueprint end to end (gather with `act`, then survival-build): never run.

## 2026-11-29: bounded tests, and gather-then-build (`survival --then-build`), NOT verified live

**Hangs.** `small_factory_splits_between_two_and_four_bots_and_is_exact` was not stuck: it passed in CI after 307 s of
CPU in an unoptimised build. With `mc-bot` optimised (`[profile.dev.package.mc-bot]`) it takes about 40 s. Real
unbounded waits that were fixed: a panicking multi-bot thread left the others at a gate for ever (gates can now be
abandoned, waits end after a stall of 15 min or 2 min after a stop), and the mock server's `accept` had no limit.
Mock-server and bot-loop tests bind `mc_bot::watchdog::watchdog`; CI jobs have `timeout-minutes` and nextest kills
slow tests.

**Pipeline.** `build-bot survival <schematic> <host:port> --then-build [--site x,y,z]`: gathers the slice plan's list
plus one scaffold item per scaffold placement, never digs or places on the build's columns, hauls what lies in far
chests into a chest beside the site, walks to the site and runs survival-build. Refused before anything is dug:
unbuildable states and materials the bot cannot get. Resume: the same command (`<state>.pipeline` keeps the site and
scaffold, `<state>.build` the build position). If a resumed build reports missing materials it stops with the list.

CI only (`survival/pipeline/tests.rs`): gathering and hauling run in the synthetic world. **The build in those tests
is a stand-in** that replays the plan and spends the items; the real executor has not run behind the pipeline, with
or without a server.

Live steps (only when the owner's server is empty; temporary 1.21.1 survival server, peaceful, normal or flat world
with trees, one bot, nothing else building):
1. A tiny blueprint (a 3x9 wall) with `--then-build --site <flat clear spot>`; compare every block over RCON and check
   that nothing outside the footprint and the depot chest changed near the site.
2. The same with `blueprints/cottage.txt`. Kill the process once while gathering and once while building; run the same
   command each time.
3. A blueprint with wool: must refuse before digging anything.
4. More than 36 stacks of materials: watch the hauling to the depot chest and the restocking from it.
5. Start far (over 100 blocks) from the site, with chests left far away by gathering.

### factory-small in survival: restock and sight fixes, NOT verified live

The live stops at step 2329 and 2611 were first addressed in d75a85b and 25e3086. This round:
* CI now runs the restock rules on a simulated 36-slot inventory with three chests holding exactly the checked stock:
  factory-small, cottage and stair-tower build to the last step with no dropped scaffold recovered, also from a
  crowded inventory. The simulation takes "can reach a chest" from the offline plan replay, so it does not test live
  walking, clicks or lag.
* Fixed by review: live and offline searches for the way to the chests used different limits (now one pair); surplus
  stacks could leave no slot for the item needed next; an empty early trip could skip the last restock place. A
  narrower search was **not** shown to be the cause of the live stop: it misses no restock place on the way to the
  plan's start in the offline replay.
* The sight rule did stall factory-small (an offline check found 19 or 20 breaks that no spot with a way back could
  see). The cause is fixed in the slicer (see "In sight by plan" in SURVIVAL_BUILD.md); the temporary opt-in that broke
  blocks without sight (`--break-unseen-scaffold`) is removed. CI (`tests/survival_sight.rs`): cottage, stair-tower and
  factory-small plan with nothing left out and pass the strict simulator with no unseen break. The sight test is the
  executor's own ray test on the simulator's blocks, treating every block that is not passable as a full cube. That
  the real server and client agree is assumed, not verified. Survival resume files and plans from before this change
  no longer match. Creative planning is unchanged (the CI dry-run output is the same as before) and its plans do break
  blocks out of sight: the creative live builds never tested a sight rule.

Live checks: factory-small survival to the end (compare every block over RCON, no kick, no rejected dig, no "out of
reach or hidden" stop); once with a nearly full inventory and the stock split over several chests.


## Update 2026-11-29: Nether stage 2, all CI-only (nothing below was run against a server)

Supersedes the "Not done" list of the first Nether update above. New in `survival/nether/`:
* No-diamond route: `cast_frame::plan_frame_cast` casts all ten frame blocks in place on a solid temporary platform that
  rises one layer at a time, with a railed staircase down; `run_frame::cast_frame` runs it and `light_cast_frame` lights.
* `refill.rs`: bucket refilling with a book of known sources; a scooped lava source is never planned again.
* `travel.rs` (safe multi-leg walking), `search.rs` (lava pools, fortresses, bounded exploration).
* `hook.rs` (`NetherStage`) is the only interface offered to the pipeline; `travel::Guard` is the per-step callback for
  eating, fighting or stopping. Nothing in `survival/run`, `build` or `combat` calls it yet.
* `build-bot nether portal|cast --dry-run`, `trip`, `hints <seed>`; live commands need `--live-untested`.
* `webui_build`: the resume session reuses the port-0 listener instead of binding the address a second time.

What CI cannot show: movement physics (jumps on the platform), server reach and ray tests, fluid flow (the synthetic
body neither spreads the poured water nor lets lava flow into a scooped hole), real pickup of dug blocks, chunk loading.
Known risks: the poured water starts spreading after 5 ticks and may push the bot before it is scooped back; the
casting walls above the water are not closed; the plan counts every temporary block as new (a few hundred cobblestone),
because dug blocks are not picked up on purpose; an interrupted cast is not resumable.

Live steps (disposable 1.21.1 flat server as in the first update, never the owner's server; peaceful):
1. Offline first: `build-bot nether cast --dry-run --steps`.
2. Make a lava pool 15 to 25 blocks from spawn, its surface level with the ground, at least 4 x 6 sources.
   Give NetherBot: `cobblestone 640` (ten stacks), `bucket`, `water_bucket`, `flint_and_steel`.
3. `build-bot nether cast 127.0.0.1:25599 --live-untested`. Watch: water push after each pour, the water fully gone
   before the next step, jumps onto new layers, trips to the lake and back, side clicks, the teardown, no fall damage
   (`data get entity NetherBot Health`), ten obsidian, a lit portal. Stop at the first deviation and keep the log.
4. In the Nether: `build-bot nether search <addr> --live-untested`; compare with `/locate structure fortress` and with
   `build-bot nether hints <seed>` using that test world's own seed.
5. Travel, bridging, gathering and `hook.rs` have no command yet; they need a harness before any live use.

What the Nether needs from `survival/combat` (not edited here; to be offered through `travel::Guard`):
* Ghasts: deflect or take cover from fireballs; never keep bridging while one has line of sight (knockback, burnt
  netherrack). Report "unsafe to bridge" to the caller.
* Blazes: fight from cover, fire damage, blaze rod pickup near spawners and lava.
* Piglins: wear or keep gold armour, never open or break their chests and gold near them; brutes always attack.
* Zombified piglins: never hit one (it angers the group). Same allowlist rule as for players for area attacks.
* Hoglins, magma cubes, wither skeletons: knockback near ledges and lava; retreat targets must pass
  `nether::hazard::safe_stand`.
* All fights: movement must not step onto cells that fail `safe_stand`.
