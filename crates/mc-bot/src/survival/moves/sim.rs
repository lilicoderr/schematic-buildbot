//! A simulated world for the bridge and clutch tests: void under a platform, the server's
//! placement checks, an optional refusal window and a speed log.
use super::bridge::{Act, Bridge, Stop};
use super::phys::{click_point, Rig, MAX_STEP};
use crate::survival::combat::grid::{Grid, Kind, TestGrid};
use crate::world::{BlockPos, Vec3};

pub const Y: i32 = 64;

pub struct Sim {
    pub grid: TestGrid,
    pub rig: Rig,
    pub blocks: i32,
    pub ticks: u32,
    pub refuse: std::ops::Range<u32>,
    pub placed: i32,
    pub fell: bool,
    pub lowest: f64,
    pub fall_start: f64,
    pub damage: f64,
    pub water_used: u32,
}

impl Sim {
    /// A 5x5 platform at height Y over an endless void, the bot on its middle.
    pub fn void(blocks: i32) -> Sim {
        let mut grid = TestGrid::flat(-1000);
        grid.fill((-2, Y - 1, -2), (2, Y - 1, 2), Kind::Solid);
        grid.fill((-2, Y, -2), (2, Y, 2), Kind::Air);
        Sim { grid, rig: Rig::at(Vec3::new(0.5, f64::from(Y), 0.5)), blocks, ticks: 0, refuse: 0..0, placed: 0, fell: false, lowest: f64::from(Y), fall_start: f64::from(Y), damage: 0.0, water_used: 0 }
    }

    /// One tick: the move, then the placement (it follows the position packet).
    pub fn apply(&mut self, a: &Act) {
        let before = self.rig.body.feet;
        let pushed = self.rig.body.vel.x.hypot(self.rig.body.vel.z);
        if a.first {
            self.place(a);
        }
        self.rig.sneak = a.sneak;
        let walk = if a.block { (a.walk.0 * 0.2, a.walk.1 * 0.2) } else { a.walk };
        self.rig.step(&self.grid, walk, a.jump);
        let moved = before.horiz_dist(self.rig.body.feet);
        assert!(moved <= MAX_STEP + pushed + 1e-9, "one move per tick, no speeding: {moved}");
        if !a.first {
            self.place(a);
        }
        self.land();
        self.ticks += 1;
        self.lowest = self.lowest.min(self.rig.body.feet.y);
        self.fell |= self.rig.body.feet.y < f64::from(Y) - 1.0;
    }

    fn place(&mut self, a: &Act) {
        if let Some((sup, face)) = a.place {
            let (eye, feet) = (self.rig.eye(), self.rig.body.feet);
            let target = sup.offset(face);
            let ok = self.blocks > 0 && !self.refuse.contains(&self.ticks) && click_point(&self.grid, eye, feet, sup, face).is_some() && !self.grid.kind(target).is_solid();
            if ok {
                self.grid.set.insert(target, Kind::Build);
                self.blocks -= 1;
                self.placed += 1;
            }
        }
    }

    /// Run a bridge to its end (or `max` ticks); returns the ticks it took.
    pub fn run(&mut self, b: &mut Bridge, max: u32) -> u32 {
        let start = self.ticks;
        while b.stop() == Stop::Running && self.ticks - start < max && !self.fell {
            let act = b.step(&self.rig, &self.grid, self.blocks, false);
            self.apply(&act);
        }
        self.ticks - start
    }
}

pub fn blocks_per_second(n: i32, ticks: u32) -> f64 {
    f64::from(n) * 20.0 / f64::from(ticks.max(1))
}

impl Sim {
    /// Fall damage: free fall of 3 blocks, none when the bot enters water on the way.
    fn land(&mut self) {
        let f = self.rig.body.feet;
        if self.grid.kind(BlockPos::new(f.x.floor() as i32, f.y.floor() as i32, f.z.floor() as i32)) == Kind::Water {
            self.fall_start = f.y;
        }
        if self.rig.body.on_ground {
            self.damage += (self.fall_start - f.y - 3.0).max(0.0);
            self.fall_start = f.y;
        } else {
            self.fall_start = self.fall_start.max(f.y);
        }
    }

    /// The server pushes the bot (arrow, blow): horizontal speed and a little lift.
    pub fn knock(&mut self, v: Vec3) {
        self.rig.body.push(v);
    }

    /// A flat ground at height Y with the bot `h` blocks above it.
    pub fn ground(h: f64) -> Sim {
        let mut s = Sim::void(64);
        s.grid = TestGrid::flat(Y);
        s.rig = Rig::at(Vec3::new(0.5, f64::from(Y) + h, 0.5));
        s.rig.body.on_ground = false;
        s.fall_start = f64::from(Y) + h;
        s
    }

    /// Carry out a clutch the planner chose. Water goes only where the bucket ray reaches.
    pub fn clutch(&mut self, c: super::clutch::Clutch, dim: super::clutch::Dim) {
        use super::clutch::{Clutch, Dim};
        match c {
            Clutch::Water { aim, ground } if dim != Dim::Nether && self.rig.eye().dist(aim) <= 4.5 => {
                self.grid.set.insert(BlockPos::new(ground.x, ground.y + 1, ground.z), Kind::Water);
                self.water_used += 1;
            }
            Clutch::PickUp { at } => {
                self.grid.set.insert(at, Kind::Air);
            }
            _ => {}
        }
    }
}
