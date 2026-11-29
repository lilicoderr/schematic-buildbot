//! What the bot has left to spend: arrows, blocks, food and the durability of its gear. Pure
//! logic over the [`View`]; the live reading of the inventory is in `supply_live.rs`.
//! Unbreaking and Infinity are not modelled (the inventory reader does not see enchantments).

use super::mobs::{Hostile, MobKind};
use super::survive::WALL_IN_BLOCKS;
use super::threat::Strength;
use super::view::View;

/// Arrows at or below this are kept for skeletons and creepers; zombies get the sword.
pub const LOW_ARROWS: i32 = 6;
/// Blocks that stay in the pack for an escape; a wall may only use what lies above them.
pub const BLOCK_RESERVE: i32 = 3;
/// Food points (bar plus carried) under which a fight of four or more mobs is not started.
pub const LONG_FIGHT_FOOD: i32 = 10;
/// A weapon with this much or less left is swapped for a spare.
pub const SWAP_AT: i32 = 2;
/// The hardest hit the shield is expected to take (an arrow or a creeper): see [`shield_wear`].
pub const BIG_HIT: f32 = 6.0;

/// Uses left of a damageable item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dur {
    pub left: i32,
    pub max: i32,
}

impl Dur {
    pub fn new(max: i32, damage: i32) -> Dur {
        Dur { left: (max - damage).max(0), max: max.max(1) }
    }
    pub fn fraction(&self) -> f32 {
        self.left as f32 / self.max as f32
    }
}

/// Gear wear and the pack's food, as far as the inventory shows it. `None` means the item is not
/// carried (or unknown): never a reason to hold back.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Wear {
    pub weapon: Option<Dur>,
    pub spare_weapon: bool,
    pub shield: Option<Dur>,
    /// The most worn armour piece.
    pub armor: Option<Dur>,
    pub bow: Option<Dur>,
    pub pickaxe: Option<Dur>,
    /// Food points carried (nutrition of every edible stack), and the number of meals.
    pub carried_food: i32,
    pub meals: i32,
    /// A lava bucket is carried (bucket.rs).
    pub lava_bucket: bool,
}

/// What a tactic costs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tactic {
    Bow { shots: i32 },
    /// A wall, pillar or funnel of this many blocks (the escape reserve stays).
    Blocks { n: i32 },
    WallIn,
    HealBehindWall,
    LongFight { mobs: i32 },
    ShieldHit { damage: f32 },
}

/// The stock of the bot at one moment.
#[derive(Debug, Clone, Copy)]
pub struct Supply {
    pub arrows: i32,
    pub blocks: i32,
    pub food: i32,
    pub wear: Wear,
}

/// Shield wear from a blocked hit: vanilla takes 1 + floor(damage) off for 3 or more damage.
pub fn shield_wear(damage: f32) -> i32 {
    if damage >= 3.0 { 1 + damage.floor() as i32 } else { 0 }
}

impl Supply {
    pub fn of(v: &View) -> Supply {
        Supply { arrows: v.bow.arrows, blocks: v.blocks, food: v.me.food, wear: v.wear }
    }

    pub fn can_afford(&self, t: Tactic) -> bool {
        let w = &self.wear;
        match t {
            Tactic::Bow { shots } => self.arrows >= shots && w.bow.is_none_or(|b| b.left > shots),
            Tactic::Blocks { n } => self.blocks - n >= BLOCK_RESERVE,
            Tactic::WallIn => self.blocks >= WALL_IN_BLOCKS,
            Tactic::HealBehindWall => w.meals > 0,
            Tactic::LongFight { mobs } => mobs < 4 || self.food + w.carried_food >= LONG_FIGHT_FOOD,
            Tactic::ShieldHit { damage } => w.shield.is_none_or(|s| s.left > shield_wear(damage)),
        }
    }

    /// 0 (stocked) to 1 (go and resupply now): the worst of arrows, blocks, food and gear.
    pub fn urgency_to_resupply(&self, has_bow: bool) -> f32 {
        let w = &self.wear;
        let short = |have: i32, full: i32| (1.0 - have as f32 / full as f32).clamp(0.0, 1.0);
        let worn = |d: Option<Dur>| d.map_or(0.0, |d| if d.left <= SWAP_AT { 1.0 } else { (0.6 - d.fraction()).max(0.0) * 1.2 });
        let weapon = if w.spare_weapon { 0.0 } else { worn(w.weapon) };
        let food = if w.meals == 0 { short(self.food, 20) * 0.9 } else { 0.0 };
        let arrows = if has_bow { short(self.arrows, 16) * 0.8 } else { 0.0 };
        [arrows, short(self.blocks, 16) * 0.5, food, weapon, worn(w.shield), worn(w.armor), worn(w.bow) * f32::from(has_bow as u8), worn(w.pickaxe) * 0.5]
            .into_iter()
            .fold(0.0, f32::max)
    }
}

/// Whether an arrow may be spent on `m` with `arrows` in the quiver.
pub fn worth_arrow(arrows: i32, m: &Hostile) -> bool {
    arrows > 0 && (arrows > LOW_ARROWS || !matches!(m.kind(), MobKind::Zombie | MobKind::Spider))
}

/// The bow is worth drawing at all: an arrow for some mob in sight, and a bow that will last.
pub fn bow_wanted(v: &View) -> bool {
    Supply::of(v).can_afford(Tactic::Bow { shots: 1 }) && v.mobs.iter().any(|m| worth_arrow(v.bow.arrows, m))
}

/// May the wall logic place `n` more blocks.
pub fn may_place(v: &View, n: i32) -> bool {
    Supply::of(v).can_afford(Tactic::Blocks { n })
}

/// The strength the decisions should reckon with: a shield that would break under the next big
/// hit is no shield, a weapon on its last uses is a bare hand.
pub fn adjust(me: Strength, wear: &Wear) -> Strength {
    let shield = me.shield && Supply { arrows: 0, blocks: 0, food: 0, wear: *wear }.can_afford(Tactic::ShieldHit { damage: BIG_HIT });
    let dying = wear.weapon.is_some_and(|d| d.left <= 1) && !wear.spare_weapon;
    Strength { shield, weapon_damage: if dying { 1.0 } else { me.weapon_damage }, ..me }
}

/// Best weapon among `(name, wear)` that is not about to break; any, when all are.
pub fn pick_weapon<'a>(cands: &[(&'a str, Option<Dur>)]) -> Option<&'a str> {
    let sturdy: Vec<&str> = cands.iter().filter(|c| c.1.is_none_or(|d| d.left > SWAP_AT)).map(|c| c.0).collect();
    let all: Vec<&str> = cands.iter().map(|c| c.0).collect();
    super::gear::best_weapon(&sturdy, true).or_else(|| super::gear::best_weapon(&all, true))
}

/// Arrows a craft makes: one flint, stick and feather give four.
pub fn arrows_craftable(flint: i32, stick: i32, feather: i32) -> i32 {
    4 * flint.min(stick).min(feather).max(0)
}
