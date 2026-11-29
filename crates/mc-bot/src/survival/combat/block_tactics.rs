//! Blocks as tactics: a wall against arrows, hiding before healing, and taking the bot's own
//! blocks down again afterwards. The decisions are pure (they only read the [`View`]); the
//! live placing goes through the ordinary [`Hands::place_block`], so reach, face and the
//! server's own timing stay vanilla.

use super::fighter::Fighter;
use super::kit;
use crate::survival::act::error::Result;
use crate::world::BlockPos;

/// Blocks one fight may place for walls, and the most the bot takes down afterwards.
pub const MAX_TACTICAL_BLOCKS: usize = 4;

impl Fighter {
    /// Place one block into `at` (chosen by the decision) and remember it as the bot's own.
    pub fn place_tactical(&mut self, at: BlockPos) -> Result<()> {
        self.lower_shield()?;
        let Some(item) = kit::FILLERS.iter().copied().find(|f| self.hands.count_of(f) > 0) else {
            return self.hands.idle(std::time::Duration::from_millis(50));
        };
        match self.hands.place_block(item, at) {
            Ok(()) => {
                if self.wall_blocks.len() < 32 {
                    self.wall_blocks.push(at);
                }
            }
            Err(e) => {
                self.hands.alive()?;
                if self.trace {
                    eprintln!("tactical block: {e}");
                }
            }
        }
        if let Some(weapon) = super::gear::best_weapon(&kit::carried(&self.hands), true) {
            self.hands.equip(weapon)?;
        }
        self.since_swing = 0;
        self.body = super::body::Body::at(self.hands.client.feet);
        Ok(())
    }

    /// After a won fight: break the blocks this module placed and nothing else. Returns how many.
    pub fn clean_up_blocks(&mut self) -> Result<u32> {
        let mine: Vec<BlockPos> = std::mem::take(&mut self.wall_blocks);
        let mut broken = 0;
        for at in mine.into_iter().take(MAX_TACTICAL_BLOCKS * 4) {
            self.hands.apply();
            // only a block that is still one of the filler blocks (it may have been replaced)
            let ours = self.hands.block_name(at).is_some_and(|n| kit::FILLERS.contains(&n));
            if ours && self.hands.placed.contains(&at) && self.hands.mine(at).is_ok() {
                broken += 1;
            }
        }
        if let Some(weapon) = super::gear::best_weapon(&kit::carried(&self.hands), true) {
            self.hands.equip(weapon)?;
        }
        self.since_swing = 0;
        self.body = super::body::Body::at(self.hands.client.feet);
        Ok(broken)
    }
}
