//! Rowing a boat on 1.21.1 (protocol 767): the packets, the steering controller and a dead-reckoning
//! model of the boat.
//!
//! The player who rides a boat owns its movement: the client simulates the boat and the server
//! just takes what move_vehicle (30) says, so the bot has to simulate it too. The paddle states
//! (31) are for the other clients' paddle animation and for the server's own boat copy. Ids and
//! fields follow the 1.21.1 reports (serverbound 22 interact, 30 move_vehicle, 31 paddle_boat,
//! 38 player_input, 57 use_item; clientbound 95 set_passengers); nothing here is live-tested yet.

use mc_proto::buf::PacketBuf;

pub const SB_INTERACT: i32 = 22;
pub const SB_MOVE_VEHICLE: i32 = 30;
pub const SB_PADDLE_BOAT: i32 = 31;
pub const SB_PLAYER_INPUT: i32 = 38;

/// Water drag per tick (the boat keeps this share of its speed and of its turning).
const DRAG: f64 = 0.9;
/// Push per tick with both paddles, and with one paddle (turning).
const THRUST: f64 = 0.04;
const TURN_THRUST: f64 = 0.005;
/// Fastest it goes on water: THRUST / (1 - DRAG) blocks per tick (8 blocks/s).
pub const TOP_SPEED: f64 = THRUST / (1.0 - DRAG);

/// What the rower asks of the boat this tick (the client's left/right/up keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub up: bool,
}

impl Input {
    /// The two paddle flags (left paddle, right paddle): pushing right works the left paddle.
    pub fn paddles(self) -> (bool, bool) {
        (self.right || self.up, self.left || self.up)
    }
}

/// Yaw difference folded into -180..180.
pub fn wrap(deg: f64) -> f64 {
    let d = deg.rem_euclid(360.0);
    if d > 180.0 {
        d - 360.0
    } else {
        d
    }
}

/// The yaw (degrees; 0 faces +z, 90 faces -x) that heads from (x, z) to (tx, tz).
pub fn heading(x: f64, z: f64, tx: f64, tz: f64) -> f64 {
    (-(tx - x)).atan2(tz - z).to_degrees()
}

/// Steering: turn by the heading error, judged where the boat will have coasted to (turning
/// carries on while the rate decays), and paddle ahead only when roughly pointing at the goal.
pub fn steer(yaw: f64, rate: f64, want: f64) -> Input {
    let coast = rate * DRAG / (1.0 - DRAG);
    let err = wrap(want - (yaw + coast));
    let now = wrap(want - yaw);
    Input {
        right: err > 3.0,
        left: err < -3.0,
        up: now.abs() < 50.0,
    }
}

/// The boat as the rowing client keeps it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sim {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f64,
    /// Degrees turned per tick.
    pub rate: f64,
    pub vx: f64,
    pub vz: f64,
}

impl Sim {
    pub fn new(x: f64, y: f64, z: f64, yaw: f64) -> Sim {
        Sim {
            x,
            y,
            z,
            yaw,
            rate: 0.0,
            vx: 0.0,
            vz: 0.0,
        }
    }

    pub fn speed(&self) -> f64 {
        self.vx.hypot(self.vz)
    }

    /// One tick. `water(x, z)` says whether a boat can float over that column; a move onto
    /// anything else is not made (the boat is beached): returns false then.
    pub fn step(&mut self, input: Input, water: &dyn Fn(f64, f64) -> bool) -> bool {
        self.rate = self.rate * DRAG + f64::from(input.right as i8) - f64::from(input.left as i8);
        self.yaw = wrap(self.yaw + self.rate);
        let push = if input.up {
            THRUST
        } else if input.left != input.right {
            TURN_THRUST
        } else {
            0.0
        };
        let r = self.yaw.to_radians();
        self.vx = self.vx * DRAG - r.sin() * push;
        self.vz = self.vz * DRAG + r.cos() * push;
        let (nx, nz) = (self.x + self.vx, self.z + self.vz);
        if !water(nx, nz) {
            self.vx = 0.0;
            self.vz = 0.0;
            return false;
        }
        (self.x, self.z) = (nx, nz);
        true
    }
}

/// Serverbound paddle_boat: left, right.
pub fn paddle_boat(input: Input) -> PacketBuf {
    let (l, r) = input.paddles();
    let mut b = PacketBuf::new();
    b.write_bool(l);
    b.write_bool(r);
    b
}

/// Serverbound move_vehicle: position, yaw, pitch.
pub fn move_vehicle(s: &Sim) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_f64(s.x);
    b.write_f64(s.y);
    b.write_f64(s.z);
    b.write_f32(s.yaw as f32);
    b.write_f32(0.0);
    b
}

/// Serverbound player_input (1.21.1): sideways, forward, flags (1 jump, 2 shift).
pub fn player_input(shift: bool) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_f32(0.0);
    b.write_f32(0.0);
    b.write_u8(if shift { 2 } else { 0 });
    b
}

/// Serverbound interact with a plain use (mounting): entity, action 0, main hand, not sneaking.
pub fn mount(entity: i32) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_varint(entity);
    b.write_varint(0);
    b.write_varint(0);
    b.write_bool(false);
    b
}

/// Serverbound interact with the attack action (breaking the boat).
pub fn hit(entity: i32) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_varint(entity);
    b.write_varint(1);
    b.write_bool(false);
    b
}

/// Serverbound use_item: hand, sequence, yaw, pitch.
pub fn use_item(sequence: i32, yaw: f32, pitch: f32) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_varint(0);
    b.write_varint(sequence);
    b.write_f32(yaw);
    b.write_f32(pitch);
    b
}

/// Clientbound set_passengers: the vehicle and who rides it.
pub fn read_passengers(b: &mut PacketBuf) -> Option<(i32, Vec<i32>)> {
    let vehicle = b.read_varint().ok()?;
    let n = b.read_varint().ok().filter(|n| (0..=64).contains(n))?;
    let ids = (0..n)
        .map(|_| b.read_varint().ok())
        .collect::<Option<Vec<_>>>()?;
    Some((vehicle, ids))
}

/// The boat item for a planks item (`None` for planks that make no boat).
pub fn boat_for(planks: &str) -> Option<String> {
    let wood = planks.strip_suffix("_planks")?;
    match wood {
        "crimson" | "warped" => None,
        "bamboo" => Some("bamboo_raft".into()),
        w => Some(format!("{w}_boat")),
    }
}
