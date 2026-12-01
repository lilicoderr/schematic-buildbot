use super::boat::*;
use super::boat_sail::{boat_cell, sail, Wire};
use crate::world::{look_at, Vec3, EYE_HEIGHT};
use mc_proto::buf::PacketBuf;
use std::io;

#[test]
fn steer_turns_toward_the_goal_and_paddles_only_when_pointed() {
    // facing +z (yaw 0); the goal is to the left of the boat (east of south is -90? no: yaw -90 faces +x)
    let i = steer(0.0, 0.0, -90.0);
    assert!(i.left && !i.right && !i.up);
    let i = steer(0.0, 0.0, 90.0);
    assert!(i.right && !i.left && !i.up);
    let i = steer(0.0, 0.0, 20.0);
    assert!(i.right && i.up);
    assert_eq!(
        steer(0.0, 0.0, 1.0),
        Input {
            left: false,
            right: false,
            up: true
        }
    );
    // wrap-around: from 170 to -170 is a short right turn
    assert!(steer(170.0, 0.0, -170.0).right);
}

#[test]
fn steer_stops_turning_early_when_already_spinning() {
    // 20 degrees off, but turning at 3 degrees/tick: it would coast past the goal
    assert!(!steer(0.0, 3.0, 20.0).right);
    assert!(steer(0.0, 3.0, 20.0).left);
}

#[test]
fn paddles_follow_the_keys() {
    assert_eq!(
        Input {
            right: true,
            ..Default::default()
        }
        .paddles(),
        (true, false)
    );
    assert_eq!(
        Input {
            left: true,
            ..Default::default()
        }
        .paddles(),
        (false, true)
    );
    assert_eq!(
        Input {
            up: true,
            ..Default::default()
        }
        .paddles(),
        (true, true)
    );
}

#[test]
fn heading_uses_the_game_yaw() {
    assert!((heading(0.0, 0.0, 0.0, 5.0)).abs() < 1e-9); // +z is yaw 0
    assert!((heading(0.0, 0.0, -5.0, 0.0) - 90.0).abs() < 1e-9); // -x is yaw 90
}

#[test]
fn the_controller_rows_a_boat_to_a_point() {
    let mut sim = Sim::new(0.5, 63.0, 0.5, 0.0);
    let (tx, tz) = (-30.0, 40.0);
    for _ in 0..400 {
        let want = heading(sim.x, sim.z, tx, tz);
        sim.step(steer(sim.yaw, sim.rate, want), &|_, _| true);
        if (sim.x - tx).hypot(sim.z - tz) < 2.5 {
            break;
        }
    }
    assert!(
        (sim.x - tx).hypot(sim.z - tz) < 2.5,
        "ended at {:.1},{:.1}",
        sim.x,
        sim.z
    );
    assert!(sim.speed() <= TOP_SPEED + 1e-9);
}

#[test]
fn the_boat_stops_at_the_shore() {
    let mut sim = Sim::new(0.5, 63.0, 0.5, 0.0);
    let water = |_: f64, z: f64| z < 10.0;
    let mut beached = false;
    for _ in 0..200 {
        beached |= !sim.step(
            Input {
                up: true,
                ..Default::default()
            },
            &water,
        );
    }
    assert!(beached && sim.z < 10.0 && sim.speed() < 0.4);
}

#[test]
fn passengers_packet_reads_back() {
    let mut b = PacketBuf::new();
    b.write_varint(300);
    b.write_varint(2);
    b.write_varint(7);
    b.write_varint(9);
    assert_eq!(read_passengers(&mut b), Some((300, vec![7, 9])));
    assert_eq!(boat_for("oak_planks").as_deref(), Some("oak_boat"));
    assert_eq!(boat_for("bamboo_planks").as_deref(), Some("bamboo_raft"));
    assert_eq!(boat_for("crimson_planks"), None);
}

/// A tiny server: lake for z in 0..30 (x anywhere), shore beyond.
#[allow(dead_code)]
struct Fake {
    log: Vec<(i32, Vec<u8>)>,
    feet: Vec3,
    boat: Option<(i32, Vec3)>,
    armed: bool,
    mounted: bool,
    hp: i32,
    picked: bool,
    ticks: u32,
    /// Where the boat was armed to appear.
    origin: Option<Vec3>,
    /// The bot cannot get out of the boat (sneaking does not dismount it).
    stuck: bool,
}

impl Fake {
    fn new(z: f64) -> Fake {
        Fake {
            log: vec![],
            feet: Vec3::new(0.5, 64.0, z),
            boat: None,
            armed: false,
            mounted: false,
            hp: 0,
            picked: false,
            ticks: 0,
            stuck: false,
            origin: None,
        }
    }
}

impl Wire for Fake {
    fn send(&mut self, id: i32, body: PacketBuf) -> io::Result<()> {
        match id {
            57 if self.armed => {
                // the boat appears only where the use's own yaw and pitch point (the server's ray)
                let mut b = body.clone();
                let (_, _) = (b.read_varint().unwrap(), b.read_varint().unwrap());
                let (yaw, pitch) = (b.read_f32().unwrap(), b.read_f32().unwrap());
                let eye = Vec3::new(self.feet.x, self.feet.y + EYE_HEIGHT, self.feet.z);
                if let Some(o) = self.origin {
                    let (want_yaw, want_pitch) = look_at(eye, o);
                    if (yaw - want_yaw).abs() < 0.01 && (pitch - want_pitch).abs() < 0.01 {
                        self.boat = Some((77, o));
                    }
                }
            }
            22 => {
                let mut b = body.clone();
                let (_, action) = (b.read_varint().unwrap(), b.read_varint().unwrap());
                if action == 0 {
                    self.mounted = true;
                } else if action == 1 {
                    self.hp += 1;
                    if self.hp >= 5 {
                        self.boat = None;
                    }
                }
            }
            30 => {
                let mut b = body.clone();
                self.feet = Vec3::new(
                    b.read_f64().unwrap(),
                    b.read_f64().unwrap(),
                    b.read_f64().unwrap(),
                );
                if let Some(x) = self.boat.as_mut() {
                    x.1 = self.feet;
                }
            }
            _ => {}
        }
        self.log.push((id, body.as_slice().to_vec()));
        Ok(())
    }
    fn tick(&mut self) -> io::Result<()> {
        self.ticks += 1;
        Ok(())
    }
    fn look(&mut self, _: Vec3) -> io::Result<()> {
        Ok(())
    }
    fn feet(&self) -> Vec3 {
        self.feet
    }
    fn water(&self, _x: i32, y: i32, z: i32) -> bool {
        y <= 62 && (0..30).contains(&z)
    }
    fn arm(&mut self, at: Vec3) {
        self.armed = true;
        self.origin = Some(at);
    }
    fn boat(&self) -> Option<(i32, Vec3)> {
        self.boat
    }
    fn mounted(&self) -> bool {
        self.mounted
    }
    fn sneak(&mut self, on: bool) -> io::Result<()> {
        if on && !self.stuck {
            self.mounted = false;
            self.feet = Vec3::new(self.feet.x, 64.0, 30.5);
        }
        Ok(())
    }
    fn pick_up(&mut self) -> io::Result<()> {
        self.picked = true;
        Ok(())
    }
}

#[test]
fn the_boat_stays_on_the_water_after_the_trip_and_is_not_taken_back() {
    // owner's rule: no walk back to collect what the bot placed; the boat is left where it landed
    let mut w = Fake::new(-0.5);
    sail(&mut w, 0.5, 33.5).expect("trip");
    assert!(!w.picked, "the boat was picked up");
    assert!(w.boat.is_some(), "the boat was broken and taken back");
}

#[test]
fn place_mount_steer_dismount_in_order() {
    let mut w = Fake::new(-0.5);
    let end = sail(&mut w, 0.5, 33.5).expect("trip");
    let ids: Vec<i32> = w.log.iter().map(|l| l.0).collect();
    let first = |id: i32| ids.iter().position(|&i| i == id).unwrap();
    let last = |id: i32| ids.iter().rposition(|&i| i == id).unwrap();
    // place (57), mount (22), move_vehicle (30) and paddle (31), shift (38), then hits (22)
    assert!(first(57) < first(22) && first(22) < first(30) && first(30) < last(31));
    assert!(last(31) < first(38), "the dismount comes after the rowing");
    assert!(ids.iter().filter(|&&i| i == 30).count() > 20);
    assert!(!w.picked && w.boat.is_some() && !w.mounted);
    assert!(end.z > 25.0 && end.z < 30.0, "left the boat at {end:?}");
}

#[test]
fn no_water_means_no_launch() {
    let mut w = Fake::new(100.5);
    let e = sail(&mut w, 0.5, 133.5).unwrap_err();
    assert!(e.to_string().contains("no water"));
}

#[test]
fn a_bot_still_seated_after_the_row_keeps_its_boat() {
    let mut w = Fake::new(-0.5);
    w.stuck = true;
    let e = sail(&mut w, 0.5, 33.5).unwrap_err();
    assert!(e.to_string().contains("could not get out"), "{e}");
    assert!(!w.picked, "take_back ran while the bot was still in the boat");
    assert!(w.boat.is_some(), "the boat was broken while the bot sat in it");
}

#[test]
fn a_boat_cell_is_water_all_round_so_the_box_stays_off_the_bank() {
    // bank at x <= 1, water (surface at y 62) from x = 2 on
    let water = |x: i32, y: i32, _z: i32| x >= 2 && y == 62;
    assert!(!boat_cell(&water, 2, 62, 0), "its west side is the bank");
    assert!(boat_cell(&water, 3, 62, 0));
    assert!(!boat_cell(&water, 3, 61, 0), "no water at that level");
}
