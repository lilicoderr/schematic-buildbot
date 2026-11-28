//! The 1.21.1 item stack on the wire: count VarInt (0 = empty), item id, component patch
//! (docs/RE/inventory_dig.md). Only components whose layout we know are skipped; a stack with any
//! other component makes the rest of its packet unreadable, which is reported, never guessed.

use mc_proto::buf::PacketBuf;

/// What the bot needs to know about a stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stack {
    pub item: i32,
    pub count: i32,
    /// Durability already used (component `damage`).
    pub damage: i32,
    /// The stack has components besides damage, so it does not merge with a plain one.
    pub extra: bool,
}

impl Stack {
    pub fn new(item: i32, count: i32) -> Self {
        Stack { item, count, damage: 0, extra: false }
    }
}

const DAMAGE: i32 = 3;

/// Skip a network NBT value.
fn skip_nbt(b: &mut PacketBuf) -> Option<()> {
    let mut rest = b.clone();
    let used = crate::nbt::network_len(&rest.read_rest())?;
    b.read_bytes(used).ok()?;
    Some(())
}

fn var(b: &mut PacketBuf) -> Option<i32> {
    b.read_varint().ok()
}

/// Read the value of component `kind`; returns the damage when it is the damage component.
fn component(b: &mut PacketBuf, kind: i32) -> Option<Option<i32>> {
    match kind {
        // custom_data, custom_name, item_name: one NBT value
        0 | 5 | 6 => skip_nbt(b)?,
        // max_stack_size, max_damage, rarity, repair_cost: VarInt
        1 | 2 | 8 | 16 => {
            var(b)?;
        }
        DAMAGE => return var(b).map(Some),
        // unbreakable, enchantment_glint_override: bool
        4 | 18 => {
            b.read_bool().ok()?;
        }
        // lore: list of NBT
        7 => {
            for _ in 0..var(b).filter(|n| (0..=256).contains(n))? {
                skip_nbt(b)?;
            }
        }
        // enchantments, stored_enchantments: (id, level) pairs and a tooltip flag
        9 | 23 => {
            for _ in 0..var(b).filter(|n| (0..=256).contains(n))? {
                var(b)?;
                var(b)?;
            }
            b.read_bool().ok()?;
        }
        // hide flags, fire_resistant, creative lock, intangible projectile: no value
        14 | 15 | 17 | 21 => {}
        _ => return None,
    }
    Some(None)
}

/// Read one optional stack. Outer `None`: unreadable. `Some(None)`: an empty slot.
pub fn read_stack(b: &mut PacketBuf) -> Option<Option<Stack>> {
    let count = var(b)?;
    if count <= 0 {
        return Some(None);
    }
    let mut s = Stack::new(var(b)?, count);
    let added = var(b).filter(|n| (0..=64).contains(n))?;
    let removed = var(b).filter(|n| (0..=64).contains(n))?;
    for _ in 0..added {
        let kind = var(b)?;
        match component(b, kind)? {
            Some(damage) => s.damage = damage,
            None => s.extra = true,
        }
    }
    for _ in 0..removed {
        var(b)?;
        s.extra = true;
    }
    Some(Some(s))
}

/// Write a stack without components.
pub fn write_plain(b: &mut PacketBuf, stack: Option<(i32, i32)>) {
    match stack {
        Some((item, count)) => {
            b.write_varint(count);
            b.write_varint(item);
            b.write_varint(0);
            b.write_varint(0);
        }
        None => b.write_varint(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_empty_and_damaged_stacks() {
        let mut b = PacketBuf::new();
        write_plain(&mut b, Some((35, 12)));
        write_plain(&mut b, None);
        // a used tool: one added component (damage = 7), none removed
        for v in [1, 800, 1, 0, DAMAGE, 7] {
            b.write_varint(v);
        }
        assert_eq!(read_stack(&mut b), Some(Some(Stack::new(35, 12))));
        assert_eq!(read_stack(&mut b), Some(None));
        assert_eq!(read_stack(&mut b), Some(Some(Stack { damage: 7, ..Stack::new(800, 1) })));
        assert_eq!(b.remaining(), 0);
    }

    #[test]
    fn unknown_components_are_not_guessed() {
        let mut b = PacketBuf::new();
        for v in [1, 5, 1, 0, 31, 9, 9] {
            b.write_varint(v);
        }
        assert_eq!(read_stack(&mut b), None);
        let mut short = PacketBuf::new();
        short.write_varint(1);
        assert_eq!(read_stack(&mut short), None);
    }
}
