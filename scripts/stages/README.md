# Per-stage live tests (Ender Dragon roadmap)

Scripts only; nothing here starts a server unless you ask. Use a disposable server
on spare ports. 25565/25575 are refused everywhere. No secrets are committed: the
RCON password is generated into the disposable folder by `stage_server.py` and read
at runtime by `stages.py` from the `server.properties` path you pass.

## 1. Prepare a server
    python stage_server.py D:\tmp\stagesrv --jar path\to\server.jar --port 25601 --rcon-port 25602 [--seed N] [--start]
`--start` launches java `-Xmx2G`, hidden, BelowNormal, logs in `console.out.log`/`console.err.log`.
Without it, only the folder is prepared. (Gamerules/commands used by the harness only ever touch this server.)

## 2. Run stages
    python stages.py --stage 2 --props D:\tmp\stagesrv\server.properties --port 25601 --bot path\to\build-bot.exe --repeat 3
Stages: 0 empty/overworld, 1 gear check, 2 diamond gear+buckets near lava -> lit portal,
3a fortress via `/locate` -> 7 blaze rods, 3b gold near piglins -> 12 pearls,
4 portal room with 14 eyes, frames filled -> enter End, 5 End with gear/bow -> dragon dead
(advancement `end/kill_dragon` only; a missing dragon entity is not a kill), 6 full run.
`--stage all` or a comma list works.

Loadout: `--gear diamond` (default, today's kit) or `--gear iron`: iron helmet/chestplate/leggings/boots
worn in the armor slots (`--worn`, default) or left in the inventory (`--unworn`), shield in the off-hand,
iron sword and pickaxe, bow, 64 arrows, 64 cooked beef, no fire_resistance. Stage 1 checks `iron_pickaxe`
in that mode.

Each run: RCON setup (clear, revoke advancements, tp, give, build), then
`build-bot survival --goal <goal> 127.0.0.1:<port> --name StageBot --minutes N`, with a timeout.
A run passes only if the bot log reports done, exit code 0, no death line, scoreboard `deaths` = 0
and the in-world check holds. A stage passes with 3 consecutive passes (`--stop-on-streak` stops early).
Output: `stage-results/results.json` plus one log per run.

Lag guard: `--server-log path\to\logs\latest.log` counts `Can't keep up` warnings written during each run
(setup included) and records `lag_warnings` and `lag_max_ms` (the worst `Running N ms`) per run. A run that
fails with `lag_max_ms` over 2000 is marked `"inconclusive": true` in `results.json` and printed as
INCONCLUSIVE (server lag). It still counts as a failed run for the streak; re-run it on a quieter machine.

Note: `--goal` is passed as-is; the goal names (`nether-portal`, `blaze-rods`, ...) are placeholders
until the bot CLI defines them. Override with `--goal`, add flags with `--bot-arg`.

## Tests
    python -m unittest test_stages     (from scripts/stages)
