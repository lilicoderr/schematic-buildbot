//! Carrying out Plan B decisions on the server: the jump-and-place of a pillar, and the lava
//! bucket. Not verified against a live server (see the PR text).

use super::fighter::Fighter;
use super::kit;
use super::wire;
use crate::survival::act::error::Result;
use crate::world::{look_at, BlockPos, Vec3};

impl Fighter {
    /// Jump, and put a block into `place` in the same tick once the feet are above its top.
    pub(super) fn rise(&mut self, place: Option<BlockPos>) -> Result<()> {
        self.lower_shield()?;
        self.sprint(false)?;
        if self.trace {
            let f = self.body.feet;
            eprintln!("rise y={:.3} og={} srv_y={:.3} place={:?} blocks={}", f.y, self.body.on_ground, self.hands.client.feet.y, place, kit::blocks(&self.hands));
        }
        if let Some(at) = place {
            if let Some(item) = kit::FILLERS.iter().copied().find(|f| self.hands.count_of(f) > 0) {
                if let Err(e) = self.hands.place_block_within(item, at, super::kit::PLACE_WAIT) {
                    self.hands.alive()?;
                    self.placing_failed();
                    if self.trace {
                        eprintln!("pillar block: {e}");
                    }
                }
            }
            self.body.feet = self.hands.client.feet;
        }
        // the jump itself is the body's: a wished jump with no walk
        self.advance_jump()
    }

    fn advance_jump(&mut self) -> Result<()> {
        self.resync_body();
        use super::world_grid::WorldGrid;
        let h = &mut self.hands;
        let grid = WorldGrid::new(h.client.ver.tables, &h.client.chunks, self.body.feet);
        self.body.step(&grid, (0.0, 0.0), true);
        h.client.feet = self.body.feet;
        h.client.send_pos_look(self.body.on_ground)?;
        self.stats.ticks += 1;
        self.since_swing += 1;
        self.tracker.tick();
        self.hands.tick()
    }

    /// Empty the lava bucket onto the floor of the free cell `at` (never picked up again).
    pub(super) fn pour(&mut self, at: BlockPos) -> Result<()> {
        self.lower_shield()?;
        self.hands.equip("lava_bucket")?;
        let point = Vec3::new(f64::from(at.x) + 0.5, f64::from(at.y), f64::from(at.z) + 0.5);
        let eye = super::sight::eye(self.body.feet);
        let (yaw, pitch) = look_at(eye, point);
        let c = &mut self.hands.client;
        (c.yaw, c.pitch) = (yaw, pitch);
        c.send_pos_look(self.body.on_ground)?;
        c.seq += 1;
        let b = wire::raise_shield(c.seq, c.yaw, c.pitch);
        c.conn.send(wire::SB_USE_ITEM, b.as_slice())?;
        if let Some(weapon) = super::supply_live::sturdy_weapon(&self.hands) {
            self.hands.equip(weapon)?;
        }
        self.since_swing = 0;
        self.advance(&mut Vec::new(), 0.0)
    }
}
