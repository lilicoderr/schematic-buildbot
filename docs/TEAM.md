# Team play

Several bots share one job through a coordinator process. Everything runs on this machine:
the coordinator listens on 127.0.0.1 only, and the bots join only the practice server
`127.0.0.1:25569`. Ports 25565 and 25575 are refused everywhere.

## Run it

```powershell
.\scripts\team.ps1 -Names Alice,Bob,Carol -Want oak_log=16 -GatherArea 0,0,60,60
```

Or by hand (three terminals or more):

```
cargo run --release --example team_coordinator -- 40100 --gather 0,64,0:logs --need oak_log=16
cargo run --release --example team_bot -- 127.0.0.1:25569 40100 Alice --id 1 --want oak_log=16 --gather-area 0,0,60,60
cargo run --release --example team_bot -- 127.0.0.1:25569 40100 Bob --id 2 --want oak_log=16 --gather-area 0,0,60,60
```

Ids must be different. Bots and the coordinator can start in any order, but a bot needs the
coordinator when it starts.

## What each part does

- `team_coordinator`: hosts the task board, ledger, danger board, role allocator and help desk
  (`survival::team::coord`) over a local TCP socket. `--gather`/`--build x,y,z[:label]` post
  tasks, `--need item=n` sets what the team must collect.
- `team_bot`: joins the server, joins the team (`Hello`), then loops (`team::runner`): heartbeat
  (position, health, gear), then by what the coordinator replies:
  - a call for help: walk there and hold, combat takes over when a mob is near;
  - night or danger for exposed roles: hold (shelter);
  - guard: walk to an interception point, otherwise hold; combat's `Fighter` fights when
    threats appear;
  - builder: claim a task and build `--plan` with `survival::build`;
  - gatherer/miner: claim a task and gather the `--want` list with `survival::run` in 90 s
    slices, only inside `--gather-area` (no area, no digging);
  - farmer/hauler: idle (not implemented).
  Items picked up are reported to the ledger.
- Combat hook: while a fight runs, `Fighter::tell_team` reports every mob it sees to the danger
  board (once per kind per second) and calls for help when health is 8 or lower or three or
  more mobs are near; it ends the call when the mobs are gone. Each bot opens a second
  connection for this so a slow answer never stalls the heartbeat. A bot without a team
  (`Fighter.team == None`) is unchanged.

## Limits

- The task position is nominal for gathering; the bot gathers its `--want` list in its area.
- Escort orders hold position (the protocol carries the builder's id, not its position);
  only interceptions and help calls make a guard walk.
- Not verified live: the whole path against a real server, build and gather under the
  coordinator, the help call round trip. Tested offline: the loop with fakes, the reporter,
  argument rules (game ports, practice server only), and a bot over a real local socket.
