//! A synthetic world that enforces the rules the loop must respect: legal steps only, reach
//! for digging, and no digging straight down, into liquid, or without the tool for the drop.

use super::body::CampMove;
use super::body::{soft, Fail, Res};
use super::ground::{carries, passable};
use super::safety::at;
use crate::nav::Cell;
use crate::survival::plan::data::Data;
use crate::survival::plan::tools::tool_of;
use crate::survival::plan::Inventory;
use crate::nav::cell_feet;
use crate::survival::act::terrain::visible_on;
use crate::survival::act::walk::SURVIVAL_REACH;
use crate::world::{eye_to_box, BlockPos, Face, Vec3, EYE_HEIGHT};
use std::collections::{BTreeMap, HashMap};

thread_local! {
    pub static LOOKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub struct Mock {
    pub terrain: fn(BlockPos) -> &'static str,
    pub changed: HashMap<BlockPos, &'static str>,
    pub inv: Inventory,
    pub feet: Cell,
    /// Dropped items lying around.
    pub drops: Vec<(BlockPos, &'static str)>,
    pub chests: HashMap<BlockPos, BTreeMap<String, u32>>,
    pub dug: u32,
    pub die_at_dig: Option<u32>,
    pub lose_at_dig: Option<u32>,
    pub deaths: u32,
    pub slots: usize,
    /// Hunger bar (20 is full).
    pub hunger: i32,
    /// Animals standing about (see `Body::animals`; the mock reports every one of them).
    pub animals: Vec<MockAnimal>,
    /// Ids fed so far, and swings taken.
    pub fed: Vec<i32>,
    pub swings: u32,
    /// Growth stage of the crops planted (the block is `wheat`, `carrots` or `potatoes`).
    pub ages: HashMap<BlockPos, u8>,
    pub health: f32,
    /// Meals that `eat` can still take (each is +6 hunger).
    pub meals: u32,
    pub creepers: Vec<Cell>,
    /// What the arbiter sees of the mobs around.
    pub threat: super::arbiter::Threat,
    pub armor: u32,
    /// Hostile mobs the body knows of (`Body::foes`) and the armour pieces worn (`Body::worn_armor`).
    pub foes: Vec<super::body::Foe>,
    pub worn: Vec<&'static str>,
    /// Offset from the death cell at which what was carried lies after `respawn` (`None`: it just vanishes).
    pub spill: Option<(i32, i32, i32)>,
    /// Cells the bot is refused a step onto (a live step that does not arrive, for the tests).
    pub refuse_steps: Vec<Cell>,
    /// How many times the loop looked at a block (a cost measure for the tests).
    pub looks: std::cell::Cell<u64>,
    /// Blazes of the camp tests: (id, health); the camp log of what the bot did.
    pub blazes: Vec<(i32, f32)>,
    pub camp_log: Vec<CampMove>,
    /// Time of day in ticks (`None`: unknown, never night); `rest` advances it.
    pub time: Option<i64>,
    /// A craft that says it worked but puts nothing in the bag (the silent loop of a live run).
    pub silent_craft: bool,
    /// Hostile mobs in sight (`Body::hostiles_near`); one shows up once `mob_at_dig` blocks were
    /// dug, and a `wall_off` shuts them out.
    pub hostiles: u32,
    /// Spiders at night: (id, cell). One comes out every `SPIDER_EVERY` ticks while none is about,
    /// walks in on the bot and dies to the guard within two blocks, leaving one string.
    pub spiders: Vec<(i32, Cell)>,
    /// Off unless a test wants spiders (the dragon fixture): they change the nights of the others.
    pub spawn_spiders: bool,
    pub spider_clock: u32,
    pub spider_seq: i32,
    pub mob_at_dig: Option<u32>,
    /// Breath in ticks and how often it ran out (the water tests want zero).
    pub air: i32,
    pub drowned: u32,
    /// Boats rowed.
    pub rowed: u32,
    /// Beds placed, lain in (`slept`: the clicks that started a sleep) and got up from.
    pub beds_placed: u32,
    pub slept: u32,
    pub woke: u32,
    /// The server refuses to let the bot sleep (monsters near): the click does nothing.
    pub refuse_sleep: bool,
    /// The next rest in bed: a mob comes close and hits the bot (health 2 down, one hostile).
    pub mob_in_bed: bool,
    /// The time of day when the bot last got up (`wake_up`).
    pub woke_at: Option<i64>,
    /// The dimension the body knows it is in (`None`: unknown).
    pub dim: Option<crate::survival::nether::dimension::Dim>,
}

impl Mock {
    pub fn new(terrain: fn(BlockPos) -> &'static str) -> Mock {
        Mock {
            terrain, changed: HashMap::new(), inv: Inventory::default(), feet: (0, 64, 0),
            drops: Vec::new(), chests: HashMap::new(), dug: 0, die_at_dig: None, lose_at_dig: None,
            deaths: 0, slots: 36, hunger: 20, animals: Vec::new(), fed: Vec::new(), swings: 0, ages: HashMap::new(),
            health: 20.0, meals: 0, creepers: Vec::new(), threat: Default::default(), armor: 0, foes: Vec::new(), worn: Vec::new(), spill: None, refuse_steps: Vec::new(),
            looks: std::cell::Cell::new(0), blazes: Vec::new(), camp_log: Vec::new(), time: None, silent_craft: false, hostiles: 0, spiders: Vec::new(), spawn_spiders: false, spider_clock: 0, spider_seq: 0, mob_at_dig: None, air: 300, drowned: 0, rowed: 0, dim: None, beds_placed: 0, slept: 0, woke: 0, refuse_sleep: false, mob_in_bed: false, woke_at: None,
        }
    }

    pub(super) fn get(&self, p: BlockPos) -> &'static str {
        self.changed.get(&p).copied().unwrap_or_else(|| (self.terrain)(p))
    }

    pub(crate) fn take(&mut self, item: &str, count: u32) -> Res<()> {
        if tool_of(item).is_some() {
            return soft("tools are not ingredients here");
        }
        match self.inv.items.get_mut(item) {
            Some(n) if *n >= count => *n -= count,
            _ => return soft(format!("mock: not {count} x {item}")),
        }
        self.inv.items.retain(|_, n| *n > 0);
        Ok(())
    }

    /// `ticks` pass; the head is under water when the cell above the feet is water.
    pub(super) fn breathe(&mut self, ticks: i32) {
        if self.get(at((self.feet.0, self.feet.1 + 1, self.feet.2))) == "water" {
            self.air -= ticks;
            if self.air < 0 {
                self.drowned += 1;
                self.air = 0;
            }
        } else {
            self.air = 300;
        }
    }

    pub(super) fn standable(&self, c: Cell) -> bool {
        let afloat = self.get(at(c)) == "water" && passable(self.get(at((c.0, c.1 + 1, c.2))));
        let wet = afloat || self.get(at(self.feet)) == "water";
        let free = |p| passable(self.get(p)) || (wet && self.get(p) == "water");
        let floats = wet && self.get(at(c)) == "water";
        (floats || carries(self.get(at((c.0, c.1 - 1, c.2))))) && free(at(c)) && free(at((c.0, c.1 + 1, c.2)))
    }

    /// Whether the live client could place a block at `p` from where the bot stands: `p` is not
    /// the bot's own cells, and some solid neighbour within reach shows the face that points at
    /// `p` (the same rule as `Hands::support_for`).
    pub(super) fn sighted(&self, p: BlockPos) -> bool {
        let feet = cell_feet(self.feet);
        let eye = Vec3::new(feet.x, feet.y + EYE_HEIGHT, feet.z);
        let solid = |q: BlockPos| !passable(self.get(q));
        let in_body = p.x == self.feet.0 && p.z == self.feet.2 && (p.y == self.feet.1 || p.y == self.feet.1 + 1);
        if in_body {
            return false;
        }
        [Face::Down, Face::North, Face::South, Face::West, Face::East, Face::Up].into_iter().any(|side| {
            let support = p.offset(side);
            solid(support) && eye_to_box(feet, support) <= SURVIVAL_REACH && visible_on(&solid, eye, support, side.opposite()).is_some()
        })
    }

    /// [`Mock::put`] for a block placed from the bot's place: refused when the live client could
    /// not see a face to click (the plain `put` accepts any free cell).
    pub(super) fn put_sighted(&mut self, item: &str, p: BlockPos) -> Res<()> {
        if !self.sighted(p) {
            return soft(format!("no visible face in reach to place {item} at {p:?}"));
        }
        self.put(item, p)
    }

    /// A block placed from the top of a jump (the live `place_block_jumping`): `p` is the neighbour
    /// column at feet + 2, the jumping box stays out of it, and the eye at the apex sees a face.
    pub(super) fn put_jump_sighted(&mut self, item: &str, p: BlockPos) -> Res<()> {
        let base = cell_feet(self.feet);
        let jump = Vec3::new(base.x, base.y + crate::motion::JUMP_ARC[crate::motion::JUMP_ARC.len() - 1], base.z);
        let eye = Vec3::new(jump.x, jump.y + EYE_HEIGHT, jump.z);
        if (p.x - self.feet.0).abs() + (p.z - self.feet.2).abs() != 1 || p.y != self.feet.1 + 2 {
            return soft(format!("{p:?} is not the neighbour column at feet + 2"));
        }
        if !passable(self.get(p)) {
            return soft(format!("{p:?} is not free"));
        }
        let hits = |v: f64, c: i32| v + 0.3 > f64::from(c) && v - 0.3 < f64::from(c) + 1.0;
        if hits(jump.x, p.x) && hits(jump.z, p.z) && jump.y + 1.8 > f64::from(p.y) && jump.y < f64::from(p.y) + 1.0 {
            return soft(format!("the jump would put the bot into {p:?}"));
        }
        let solid = |q: BlockPos| !passable(self.get(q));
        let seen = [Face::Down, Face::North, Face::South, Face::West, Face::East, Face::Up].into_iter().any(|side| {
            let support = p.offset(side);
            solid(support) && eye_to_box(jump, support) <= SURVIVAL_REACH && visible_on(&solid, eye, support, side.opposite()).is_some()
        });
        if !seen {
            return soft(format!("no face in sight from the top of a jump at {p:?}"));
        }
        self.put(item, p)
    }

    pub(super) fn put(&mut self, item: &str, p: BlockPos) -> Res<()> {
        let name = Data::get().blocks.get_key_value(item).map(|b| &**b.0);
        let name: &'static str = name.ok_or_else(|| Fail::Soft(format!("{item} is no block")))?;
        assert!(
            passable(self.get(p)) || self.get(p) == "water",
            "placed into {}",
            self.get(p)
        );
        self.take(item, 1)?;
        self.changed.insert(p, name);
        Ok(())
    }
}

pub(super) fn drop_of(block: &str) -> Option<&str> {
    match block {
        "stone" => Some("cobblestone"),
        "grass_block" => Some("dirt"),
        "iron_ore" => Some("raw_iron"),
        "coal_ore" => Some("coal"),
        "gravel" => Some("flint"),
        "diamond_ore" => Some("diamond"),
        b if b.ends_with("_leaves") => None,
        b => Some(b),
    }
}

#[derive(Debug, Clone)]
pub struct MockAnimal {
    pub id: i32,
    pub species: &'static str,
    pub at: Cell,
    pub hp: i32,
    pub baby: bool,
    pub named: bool,
    pub white: bool,
    /// The wool byte (see `Animal::wool`): colour in the low four bits, 0x10 sheared.
    pub wool: u8,
}

/// Ticks (steps or rests) between two spiders at night.
const SPIDER_EVERY: u32 = 4;

impl Mock {
    /// One tick at night: a spider comes out when none is about, every spider walks two blocks
    /// toward the bot, and one within two blocks is killed (the guard) and drops its string.
    pub(super) fn spider_tick(&mut self) {
        if !self.spawn_spiders || !self.time.is_some_and(crate::survival::act::wear::night) {
            return;
        }
        self.spider_clock += 1;
        if self.spiders.is_empty() && self.spider_clock >= SPIDER_EVERY {
            self.spider_clock = 0;
            self.spider_seq += 1;
            self.spiders.push((self.spider_seq, (self.feet.0 + 8, self.feet.1, self.feet.2)));
        }
        let feet = self.feet;
        for (_, at) in self.spiders.iter_mut() {
            at.0 += (feet.0 - at.0).clamp(-2, 2);
            at.2 += (feet.2 - at.2).clamp(-2, 2);
        }
        let (near, far): (Vec<_>, Vec<_>) = std::mem::take(&mut self.spiders)
            .into_iter()
            .partition(|(_, at)| (at.0 - feet.0).abs().max((at.2 - feet.2).abs()) <= 2);
        self.spiders = far;
        for (_, at) in near {
            self.drops.push((BlockPos::new(at.0, at.1, at.2), "string"));
        }
    }
}

impl MockAnimal {
    pub fn new(id: i32, species: &'static str, at: Cell) -> MockAnimal {
        MockAnimal { id, species, at, hp: 10, baby: false, named: false, white: true, wool: 0 }
    }
}

/// What a kill leaves lying there.
pub(super) fn animal_drops(species: &str) -> &'static [&'static str] {
    match species {
        "cow" => &["beef", "beef", "leather"],
        "pig" => &["porkchop", "porkchop"],
        "sheep" => &["mutton"],
        "chicken" => &["chicken", "feather"],
        "rabbit" => &["rabbit"],
        _ => &[],
    }
}
