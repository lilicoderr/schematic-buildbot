//! The bed strike (optional, off unless asked): beds explode in the End. One placed within
//! reach of the perched dragon's head hurts it for up to ~45 and the bot with it, so the rules
//! are strict. A bed blast has power 5: blocks stop it, so cover between the bed and the bot
//! takes all the damage away, but the bot must not rely on a thin wall alone.
//! **Not live-tested; only the safety decision is implemented here.**

/// Beds for a 200 hp dragon at ~45 expected per bed, plus one miss.
pub const BEDS: u32 = 5;
/// Never start or continue a strike below this health (explosion worst case through a gap is 12).
pub const MIN_HEALTH: f32 = 14.0;
/// Blocks between the bot and the bed: the click reaches 4.5, so this is the farthest that can be
/// had; the wall between them (`MIN_COVER`) is what takes the blast away.
pub const MIN_BEHIND: f64 = 3.5;
/// Cover thickness in blocks (full cubes) on the line between bed and bot.
pub const MIN_COVER: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strike {
    Go,
    /// Wait where you are (a fine strike, but something is not ready yet).
    Hold(&'static str),
    /// Give up the strike for good and fall back to the sword and crystals.
    Abort(&'static str),
}

pub struct Situation {
    pub health: f32,
    pub beds: u32,
    /// Horizontal distance from the bot to the bed's block.
    pub distance: f64,
    /// Full blocks on the line from the bed to the bot's head and feet (the smaller of both).
    pub cover: u32,
    pub dragon_perched: bool,
    pub in_end: bool,
    /// Another bed or an end crystal would blast with this one (chain).
    pub crystal_near_bed: bool,
}

pub fn decide(s: &Situation) -> Strike {
    if !s.in_end {
        return Strike::Abort("a bed only explodes outside the Overworld; here it would just set a spawn");
    }
    if s.health < MIN_HEALTH {
        return Strike::Abort("health below 14");
    }
    if s.beds == 0 {
        return Strike::Abort("no beds left");
    }
    if s.distance < MIN_BEHIND || s.cover < MIN_COVER {
        return Strike::Hold("not behind cover at 3.5 blocks or more");
    }
    if s.crystal_near_bed {
        return Strike::Hold("a crystal would join the blast");
    }
    if !s.dragon_perched {
        return Strike::Hold("the dragon is not perched");
    }
    Strike::Go
}
