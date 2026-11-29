use super::*;
use crate::survival::act::slot::write_plain;

fn slot_packet(id: i8, state: i32, slot: i16, stack: Option<(i32, i32)>) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_i8(id);
    b.write_varint(state);
    b.write_i16(slot);
    write_plain(&mut b, stack);
    b
}

fn content_packet(id: u8, n: usize, at: usize, stack: (i32, i32)) -> PacketBuf {
    let mut b = PacketBuf::new();
    b.write_u8(id);
    b.write_varint(4);
    b.write_varint(n as i32);
    for i in 0..n {
        write_plain(&mut b, (i == at).then_some(stack));
    }
    write_plain(&mut b, None);
    b
}

#[test]
fn player_content_and_counts() {
    let mut inv = Inventory::default();
    inv.on_content(&mut content_packet(0, PLAYER_SLOTS, 36, (7, 5))).unwrap();
    assert_eq!((inv.state_id, inv.count(7)), (4, 5));
    assert_eq!(inv.held(), Some(Stack::new(7, 5)));
    inv.on_slot(&mut slot_packet(0, 9, 10, Some((7, 2)))).unwrap();
    assert_eq!((inv.state_id, inv.count(7), inv.free_storage_slots()), (9, 7, 34));
}

#[test]
fn container_storage_is_the_players() {
    let mut inv = Inventory { open: Some(Window { id: 3, ..Default::default() }), ..Default::default() };
    // crafting table: 10 own slots + 36; window slot 37 is the first hotbar slot
    inv.on_content(&mut content_packet(3, 46, 37, (8, 4))).unwrap();
    assert_eq!(inv.player.slots[HOTBAR_START], Some(Stack::new(8, 4)));
    inv.on_slot(&mut slot_packet(3, 5, 10, Some((9, 1)))).unwrap();
    assert_eq!(inv.player.slots[9], Some(Stack::new(9, 1)));
    // a window that is not open is ignored
    assert!(inv.on_slot(&mut slot_packet(2, 5, 10, None)).is_none());
}

#[test]
fn cursor_and_direct_inventory_updates() {
    let mut inv = Inventory::default();
    inv.on_slot(&mut slot_packet(-1, 2, -1, Some((3, 1)))).unwrap();
    assert_eq!((inv.cursor_reports, inv.carried), (1, Some(Stack::new(3, 1))));
    inv.on_slot(&mut slot_packet(-2, 0, 2, Some((4, 6)))).unwrap();
    assert_eq!(inv.player.slots[38], Some(Stack::new(4, 6)));
}

#[test]
fn furnace_data() {
    let mut inv = Inventory { open: Some(Window { id: 1, ..Default::default() }), ..Default::default() };
    let mut b = PacketBuf::new();
    b.write_u8(1);
    b.write_i16(2);
    b.write_i16(150);
    inv.on_data(&mut b).unwrap();
    assert_eq!(inv.window().data[2], 150);
}

#[test]
fn a_short_player_window_is_refused() {
    let mut inv = Inventory::default();
    assert!(inv.on_content(&mut content_packet(0, 3, 0, (7, 5))).is_none());
    assert_eq!((inv.player.slots.len(), inv.count(7)), (PLAYER_SLOTS, 0));
}
