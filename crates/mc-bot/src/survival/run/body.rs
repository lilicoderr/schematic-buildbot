//! What the loop needs from a player: the world it sees and the actions it can take. The real
//! implementation wraps the action layer (`survival::act`); tests use a synthetic world.

use crate::nav::Cell;
use crate::survival::plan::Inventory;
use crate::world::BlockPos;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// This attempt failed; another target or a retry may work.
    Soft(String),
    /// The bot died.
    Died,
    /// The connection is gone or the user stopped the run: save and leave.
    Lost(String),
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fail::Soft(s) | Fail::Lost(s) => f.write_str(s),
            Fail::Died => f.write_str("died"),
        }
    }
}

pub type Res<T> = Result<T, Fail>;

pub fn soft<T>(why: impl Into<String>) -> Res<T> {
    Err(Fail::Soft(why.into()))
}

/// What the planner counts as owned: the bag, plus the armor worn (`worn_armor`) and the off-hand
/// shield (`has_shield`). Only planning reads this; the bag alone (`carried`) is what crafting,
/// storing and dropping work on. `has_shield` does not say which shield, so a bag shield is not
/// counted a second time.
pub fn owned<B: Body + ?Sized>(body: &B) -> Inventory {
    let mut have = body.carried();
    for piece in body.worn_armor() {
        have.add(piece, 1, None);
    }
    if body.has_shield() && !have.items.contains_key("shield") {
        have.add("shield", 1, None);
    }
    have
}

/// One crafting job: grid rows of item names ("" is a hole).
#[derive(Debug, Clone)]
pub struct CraftJob {
    pub rows: Vec<Vec<String>>,
    pub output: String,
    pub times: u32,
}

#[derive(Debug, Clone)]
pub struct SmeltJob {
    pub input: String,
    pub output: String,
    pub count: u32,
    pub fuel: String,
    pub fuel_count: u32,
}

/// A hostile mob the body knows of: where it stands, and whether it is a skeleton.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foe {
    pub at: Cell,
    pub skeleton: bool,
}

pub trait Body {
    fn feet(&self) -> Cell;
    /// Server corrections so far: teleports the server sent to take a move back. Only the change
    /// counts. Bodies without a server (mocks) have none.
    fn corrections(&self) -> u32 {
        0
    }
    /// Capture for a stall (the no-progress watchdog fired): the bot's own view of the blocks in a
    /// 7x7x7 cube around the bot and around the nearest of `look_for`, with its position `before`
    /// (at the last progress) and now. Only a live body with `MCBOT_STALL_DIR` set writes anything.
    fn dump_stall(&self, _note: &str, _before: Cell, _look_for: &[&str]) {}
    /// Block name at `p`; `None` while the chunk is not loaded.
    fn block(&self, p: BlockPos) -> Option<&'static str>;
    /// The carried items, tools with their remaining durability. Worn armor and the off-hand are
    /// not in here (see [`owned`]), so no action that works on the bag reaches for them.
    fn carried(&self) -> Inventory;
    fn free_slots(&self) -> usize;
    fn food(&self) -> i32;

    /// Move to a neighbouring cell whose way is already clear (walk, jump one up, drop <= 3).
    fn step(&mut self, to: Cell) -> Res<()>;
    /// Rise one block through the water the bot is in.
    fn swim_up(&mut self) -> Res<()>;
    /// Break a block in reach with the best tool held.
    fn dig(&mut self, p: BlockPos) -> Res<()>;
    /// Whether `p` can be clicked from where the bot stands.
    fn can_reach(&self, p: BlockPos) -> bool;
    /// Put `item` under the cell next to the bot and keep standing (bridging).
    fn bridge(&mut self, item: &str, floor: BlockPos) -> Res<()>;
    /// Jump and put `item` under the own feet: the bot ends one block higher.
    fn pillar(&mut self, item: &str) -> Res<()>;
    /// Place `item` somewhere next to the bot.
    fn place_nearby(&mut self, item: &str) -> Res<BlockPos>;
    /// Walk to drops of `items` (all if empty) within `radius` and pick them up.
    fn collect(&mut self, items: &[&str], radius: f64) -> Res<()>;
    fn craft(&mut self, job: &CraftJob, table: Option<BlockPos>) -> Res<()>;
    fn smelt(&mut self, furnace: BlockPos, job: &SmeltJob) -> Res<()>;
    /// Move up to `count` of each item into the chest; returns what was moved.
    fn deposit(&mut self, chest: BlockPos, items: &[(String, u32)]) -> Res<Vec<(String, u32)>>;
    fn withdraw(&mut self, chest: BlockPos, item: &str, count: u32) -> Res<u32>;
    fn eat(&mut self) -> Res<()>;
    /// Come back after [`Fail::Died`].
    fn respawn(&mut self) -> Res<()>;
    /// Whether it is dark enough for hostile mobs to spawn on the surface (unknown: no).
    /// Hands that can work near lava (obsidian, portals); `None` for bodies that cannot.
    fn nether(&mut self) -> Option<&mut dyn crate::survival::nether::body::NetherBody> {
        None
    }
    fn is_night(&self) -> bool {
        false
    }
    /// Game time of day in ticks (the world-time packet), when known.
    fn day_time(&self) -> Option<i64> {
        None
    }
    /// Breath left in ticks (300 is full), when the body knows it; `None`: the loop keeps count.
    fn air(&self) -> Option<i32> {
        None
    }
    /// Make a boat from carried planks, board it and row straight toward (x, z) while there is
    /// water ahead; returns where the bot is put ashore (or the last water it reached).
    fn boat_across(&mut self, _x: i32, _z: i32) -> Res<Cell> {
        soft("this body cannot row a boat")
    }
    fn health(&self) -> f32 {
        20.0
    }
    /// The stronghold actions (eyes of ender, digging in, the portal) when the body has them.
    fn strong(&mut self) -> Option<&mut dyn crate::survival::stronghold::body::StrongBody> {
        None
    }
    /// Hostile mobs known within `radius` blocks of `at`.
    fn hostiles_near(&self, _at: Cell, _radius: f64) -> u32 {
        0
    }
    /// Every hostile mob known to the body (positions as the tracker has them).
    fn foes(&self) -> Vec<Foe> {
        Vec::new()
    }
    /// Names of the armour pieces worn (helmet, chestplate, leggings, boots slots).
    fn worn_armor(&self) -> Vec<&'static str> {
        Vec::new()
    }
    /// Put the best armor carried on (see `gear::armor_to_wear`). Bodies that cannot do it say so.
    fn wear_best(&mut self) -> Res<()> {
        Ok(())
    }
    /// Throw `count` of `item` away; returns how many went.
    fn toss(&mut self, _item: &str, _count: u32) -> Res<u32> {
        soft("this body cannot throw things away")
    }
    /// Passive animals of the huntable species within `radius` blocks, nearest first.
    fn animals(&self, _radius: f64) -> Vec<Animal> {
        Vec::new()
    }
    /// Swing the best weapon at animal `id`, which must be within reach: one hit.
    fn attack(&mut self, _id: i32) -> Res<()> {
        soft("this body cannot attack")
    }
    /// Offer `item` to animal `id` (breeding).
    fn feed(&mut self, _id: i32, _item: &str) -> Res<()> {
        soft("this body cannot feed animals")
    }
    /// Right-click the top of the block `p` holding `item` (hoe, seeds, bone meal).
    fn use_on(&mut self, _item: &str, _p: BlockPos) -> Res<()> {
        soft("this body cannot use items on blocks")
    }
    /// Place the bed `item` with its foot on `foot` and its head one cell toward `toward`
    /// (cardinal). Both cells must be free and the foot must stand on something.
    fn place_bed(&mut self, _item: &str, _foot: BlockPos, _toward: (i32, i32)) -> Res<()> {
        soft("this body cannot place a bed")
    }
    /// Right-click the bed at `at` to lie down (refused by the server with monsters near or in
    /// the day). Returns Ok when the click was sent; whether the bot sleeps shows in the time.
    fn sleep_in_bed(&mut self, _at: BlockPos) -> Res<()> {
        soft("this body cannot sleep")
    }
    /// Get up out of a bed (player command: stop sleeping).
    fn wake_up(&mut self) -> Res<()> {
        soft("this body cannot leave a bed")
    }
    /// The `age` of the crop block at `p`, if it is one.
    fn crop_age(&self, _p: BlockPos) -> Option<u8> {
        None
    }
    /// Armor points worn.
    fn armor_points(&self) -> u32 {
        0
    }
    fn has_shield(&self) -> bool {
        false
    }
    fn has_bow(&self) -> bool {
        false
    }
    /// Tick-level control in the End, for bodies that have it (the dragon fight).
    fn end_body(&mut self) -> Option<&mut dyn crate::survival::end::driver::EndBody> {
        None
    }
    /// The mobs around, as the arbiter ranks them (nothing known: no threat).
    fn threat(&self) -> super::arbiter::Threat {
        super::arbiter::Threat::default()
    }
    /// Cells of the creepers known nearby.
    fn creepers(&self) -> Vec<Cell> {
        Vec::new()
    }
    /// Put a block into the cell next to the bot on the side of `toward` (foot level first,
    /// then head level): a wall between the bot and what comes from there.
    fn wall_off(&mut self, _toward: Cell) -> Res<()> {
        soft("this body cannot wall itself off")
    }
    /// The blocks this body placed itself (the bot's own, see `Run::sync_placed`); read only.
    fn placed_cells(&self) -> Vec<BlockPos> {
        Vec::new()
    }
    /// Blazes in sight (fortress camp), with what the camp decision needs of each.
    fn blazes(&self) -> Vec<BlazeSeen> {
        Vec::new()
    }
    /// Put `item` into the open cell `p` (a camp wall); the cell must be in reach.
    fn place_at(&mut self, _item: &str, _p: BlockPos) -> Res<()> {
        soft("this body cannot place blocks at a cell")
    }
    /// Put `item` into `p` from the top of a jump (the neighbour column at feet + 2): the way to
    /// reach a roof cell that cannot be seen from the floor.
    fn place_jump_at(&mut self, _item: &str, _p: BlockPos) -> Res<()> {
        soft("this body cannot place from a jump")
    }
    /// One tick of the camp fight: shield up toward a blaze, sword it, shoot it, leave fire.
    fn camp_move(&mut self, _m: CampMove) -> Res<()> {
        soft("this body cannot fight a blaze camp")
    }
    fn on_fire(&self) -> bool {
        false
    }
    /// Rain is falling (endermen teleport away in it).
    fn raining(&self) -> bool {
        false
    }
    /// Endermen in sight, nearest first.
    fn endermen(&self) -> Vec<super::endermen::Ender> {
        Vec::new()
    }
    /// Turn to look at the point (x, y, z).
    fn look_at_point(&mut self, _p: (f64, f64, f64)) -> Res<()> {
        soft("this body cannot turn its head")
    }
    /// Fight what comes for up to `millis`; true if a blow landed.
    fn fight_around(&mut self, _millis: u64) -> Res<bool> {
        soft("this body cannot fight")
    }
    /// Trade gold ingots with piglins until `want` more ender pearls are carried; the pearls gained.
    fn barter_pearls(&mut self, _want: u32, _max_ingots: u32) -> Res<u32> {
        soft("this body cannot barter")
    }
    /// The dimension the body stands in, when it knows (`None`: the stage hooks assume they were
    /// started in the right one, as the per-stage live tests do).
    fn dimension(&self) -> Option<crate::survival::nether::dimension::Dim> {
        None
    }
    /// Step into the lit portal (Nether or End) the bot stands at, and arrive on the other side
    /// (the server scales the position: x and z are 8 times larger in the Overworld).
    fn use_portal(&mut self) -> Res<()> {
        soft("this body cannot step through a portal")
    }
    /// Let time pass while answering the server.
    fn rest(&mut self, millis: u64) -> Res<()>;

    fn count(&self, item: &str) -> u32 {
        let inv = self.carried();
        let tools = inv.tools.iter().filter(|t| t.0 == item).count() as u32;
        inv.items.get(item).copied().unwrap_or(0) + tools
    }
}

/// A living animal in sight, as far as hunting and breeding need to know it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animal {
    pub id: i32,
    /// "cow", "pig", "sheep", "chicken" or "rabbit": only these are ever reported, so a
    /// player, a villager, an iron golem or a pet can never be picked as prey.
    pub species: &'static str,
    pub at: Cell,
    pub baby: bool,
    /// Has a custom name (somebody's pet or livestock): left alone.
    pub named: bool,
    /// Not sheared or dyed (matters for sheep and `white_wool`; true for the others).
    pub white: bool,
    /// The sheep's wool byte: colour in the low four bits (0 white), 0x10 when sheared; 0 for the
    /// others. A sheep is unsheared when `wool & 0x10 == 0`.
    pub wool: u8,
}

/// A blaze in sight: `volley` is true from just before its fireballs leave until they landed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlazeSeen {
    pub id: i32,
    pub distance: f64,
    pub sees_me: bool,
    pub volley: bool,
    /// Eye to the nearest point of its hitbox (the sword's reach is measured from here).
    pub eye_dist: f64,
    /// Its feet minus mine.
    pub dy: f64,
    /// Its health as the tracker knows it (shots are focused on the weakest).
    pub health: f32,
    /// An arrow loosed from here along its arc reaches it (no wall of the cover in the way).
    pub line: bool,
    /// A fireball is predicted to reach me within a few ticks (same for every blaze).
    pub incoming: bool,
    /// Where it hovers (block x and z).
    pub at: (i32, i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CampMove {
    Shield(i32),
    Strike(i32),
    Shoot(i32),
    StepOutOfFire,
}
