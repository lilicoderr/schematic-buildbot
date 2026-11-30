# Ender Dragon plan

Roadmap from an empty inventory to a dead Ender Dragon, in seven stages. Each stage has a
`Goal` (`crates/mc-bot/src/survival/goal.rs`) and a hook function
(`crates/mc-bot/src/survival/dragon.rs`) that stays `NotImplemented` until its module lands.

## Rules

- Never fly. The bot only stands on blocks it placed or the world has.
- Never touch ports 25565 or 25575. Live tests use disposable servers on other ports.
- Every stage has a defined test start state (`scripts/stages/stages.py`, `setupN`).
- A stage passes only with 3 consecutive live wins, none with a death.

## Stages

| # | Stage | Done when | Goal |
|---|-------|-----------|------|
| 0 | Foundations | empty inventory to diamonds without dying | `DiamondGear` (`stage0`) |
| 1 | Gear | diamond pickaxe and sword, iron armor, shield, 2 buckets, flint and steel, bow and 64 arrows, bed | `DiamondGear` / `KillDragon` kit (`gear`) |
| 2 | Nether portal | portal built (obsidian from water-on-lava casting, or mined with the diamond pickaxe) and lit | `NetherReady` (`nether-portal`) |
| 3 | Nether | fortress found, at least 7 blaze rods, at least 12 ender pearls (piglin bartering first, endermen as backup) | `BlazeRods(7)`, `EnderPearls(12)` |
| 4 | Stronghold | at least 12 eyes of ender, two-throw triangulation, travel, dig down, portal room found | `EyesOfEnder(12)`, `StrongholdPortal` (`enter-end`) |
| 5 | The End | fill the frame; destroy crystals (bow for open ones, climb and break caged ones); hit the dragon while it perches; avoid its breath; never look at endermen; no void falls | `KillDragon` (`kill-dragon`) |
| 6 | Full run | stages 0-5 back to back from nothing | `KillDragon` (`ender-dragon`) |

## Module owners

| Module | Stage | Owns |
|--------|-------|------|
| `nether/obsidian.rs` | 2 | obsidian by casting or mining, portal frame, ignite |
| `nether/fortress.rs` | 3 | fortress search and walking it safely |
| `nether/blaze.rs` | 3 | blaze fights, rod pickup |
| `nether/barter.rs` | 3 | gold, piglins, pearl trades |
| `survival/stronghold/*` | 4 | eyes, triangulation, travel, dig down, portal room |
| `survival/end/*` | 5 | frame fill, crystals, perch hits, breath, enderman gaze, void safety |
| `scripts/stages/*` | all | test harness, per-stage setup and checks |

## Hooks

Every hook is `pub fn name<B: Body>(run: &mut Run<B>, ...) -> Outcome` in
`survival/dragon.rs`. `Done` means the stage's end state holds; `NotImplemented(msg)` means the
module is missing; `Stuck`, `NeedsPerson` and `Interrupted` keep their meaning. An owner
replaces only the body of their function and keeps the signature.

```rust
pub fn nether_ready<B: Body>(run: &mut Run<B>) -> Outcome;                // nether/obsidian.rs
pub fn blaze_rods<B: Body>(run: &mut Run<B>, n: u32) -> Outcome;          // nether/fortress.rs, blaze.rs
pub fn ender_pearls<B: Body>(run: &mut Run<B>, n: u32) -> Outcome;        // nether/barter.rs
pub fn eyes_of_ender<B: Body>(run: &mut Run<B>, n: u32) -> Outcome;       // survival/stronghold
pub fn stronghold_portal<B: Body>(run: &mut Run<B>) -> Outcome;           // survival/stronghold
pub fn kill_dragon<B: Body>(run: &mut Run<B>) -> Outcome;                 // survival/end
```

`survive_with` runs the goal's gear stages first, then `dragon::run_stage(run, goal)`.

## CLI

`build-bot survival --goal iron|diamond|nether|dragon <host:port> [--name N] [--minutes M]`
runs `survive_until` (readiness gates and the reserve on). `--want` stays optional with
`--goal`; wants given too are gathered after the goal. The harness names `stage0`, `gear`,
`nether-portal`, `blaze-rods`, `ender-pearls`, `enter-end`, `kill-dragon` and `ender-dragon`
are accepted as well. A stage without a module prints `not implemented yet: ...` and exits 6.
The last log line is `done:`, `stuck:`, `stopped (` as the harness parser expects.

## Speedrun (`--goal speedrun`)

`survival/speedrun/`: minimal kit (stone tools, iron pickaxe, 2 buckets, flint and steel, shield; no diamonds),
cast-frame portal, one Nether trip for rods and pearls (counts from `route::fetch`), a Nether leg to the
stronghold when `route::nether_shortcut` says it pays, and an optional bed strike with the safety rules in
`bed.rs` (not wired into the End driver yet). `speedrun/time.rs` compares the stage times with `--goal dragon`.

## Portal transit (nether/transit.rs, portal_link.rs)

Linking rules used (vanilla 1.21.1): a portal looks for an existing one in a square around the scaled position, 16 blocks in the Nether, 128 in the Overworld; only if none is there a new one is built. `portal_link::linked` predicts that pick from the portal memory, so a known portal is reused instead of building a duplicate (`return_plan` also treats a never-crossed portal as the way home when the server would pick the origin).

- `transit::return_home(&mut traveller)`: the way home after a Nether trip: a known portal, or one built at origin/8 (10 obsidian, flint and steel, 10 cobblestone must be carried; checked before walking). Verifies the arrival is within 136 blocks of the origin.
- `transit::nether_crossing(&mut traveller, (x, z), slack)`: the shortcut when `speedrun::route::nether_shortcut` says so. The stronghold stage calls it with the Overworld estimate (`speedrun::route::nether_target` is only the Nether-side point): enters the Nether, walks to target/8 with `Traveller::travel_near` (bridging via the Fighter), leaves by a known portal ending near the target or builds one, and checks the arrival is within `slack` (use 140 or more for a portal that may link to an existing one). Needs 20 obsidian when no portal is known at either end; `transit::obsidian_needed` tells how many to carry before setting out, and the call refuses before entering the Nether when short.
