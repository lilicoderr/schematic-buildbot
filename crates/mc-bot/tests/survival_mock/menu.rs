//! A minimal player window: pickup / place-one / shift-click and one 2x2 recipe (log -> planks),
//! answering like vanilla: changed slots, then the real cursor.

use crate::mock::Peer;
use mc_bot::survival::act::ids as sid;
use mc_bot::survival::act::slot::{read_stack, write_plain};
use mc_proto::buf::PacketBuf;

type Stack = Option<(i32, i32)>;

pub struct Menu {
    slots: [Stack; 46],
    cursor: Stack,
    state: i32,
    log: i32,
    planks: i32,
}

impl Menu {
    pub fn new(log: i32, planks: i32) -> Self {
        Menu { slots: [None; 46], cursor: None, state: 1, log, planks }
    }

    pub fn send_all(&mut self, p: &mut Peer) {
        let mut b = PacketBuf::new();
        b.write_u8(0);
        b.write_varint(self.state);
        b.write_varint(46);
        for s in self.slots {
            write_plain(&mut b, s);
        }
        write_plain(&mut b, self.cursor);
        p.send(sid::CB_CONTAINER_SET_CONTENT, &b);
    }

    fn send_slot(&mut self, p: &mut Peer, window: i8, slot: i16, stack: Stack) {
        self.state += 1;
        let mut b = PacketBuf::new();
        b.write_i8(window);
        b.write_varint(self.state);
        b.write_i16(slot);
        write_plain(&mut b, stack);
        p.send(sid::CB_CONTAINER_SET_SLOT, &b);
    }

    pub fn give(&mut self, p: &mut Peer, slot: usize, item: i32, count: i32) {
        self.slots[slot] = Some((item, count));
        self.send_slot(p, 0, slot as i16, self.slots[slot]);
    }

    pub fn click(&mut self, p: &mut Peer, body: &mut PacketBuf) {
        assert_eq!(body.read_u8().unwrap(), 0, "only the player window here");
        body.read_varint().unwrap();
        let slot = body.read_i16().unwrap() as usize;
        let button = body.read_u8().unwrap();
        let kind = body.read_varint().unwrap();
        assert_eq!(body.read_varint().unwrap(), 0, "the bot claims no changed slots");
        assert!(read_stack(body).unwrap().is_some(), "the claimed cursor forces an answer");
        let before = self.slots;
        match (kind, button) {
            (1, _) if slot == 0 && before[0].is_some() => {
                let free = (9..45).find(|&i| self.slots[i].is_none()).unwrap();
                self.slots[free] = before[0];
                (1..5).for_each(|i| self.slots[i] = None);
            }
            (0, 0) => std::mem::swap(&mut self.cursor, &mut self.slots[slot]),
            (0, 1) => {
                let (item, count) = self.cursor.expect("right click needs a cursor");
                let there = self.slots[slot].map_or(0, |s| s.1);
                self.slots[slot] = Some((item, there + 1));
                self.cursor = (count > 1).then_some((item, count - 1));
            }
            other => panic!("unexpected click {other:?}"),
        }
        self.slots[0] = self.slots[1..5].iter().flatten().eq([&(self.log, 1)]).then_some((self.planks, 4));
        for (i, old) in before.iter().enumerate() {
            if self.slots[i] != *old {
                self.send_slot(p, 0, i as i16, self.slots[i]);
            }
        }
        let cursor = self.cursor;
        self.send_slot(p, -1, -1, cursor);
    }
}
