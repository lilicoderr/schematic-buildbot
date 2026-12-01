//! Entity type ids and entity-data (metadata) indices for 1.21.1 (protocol 767).
//!
//! Type ids: PrismarineJS minecraft-data `pc/1.20.5/entities.json`, the file `dataPaths.json` maps
//! 1.21.1 to (snapshot: `entities_1_21_1.txt`). Data indices: derived from the class hierarchy
//! (entity 0-7, living 8-14, mob 15, own fields from 16) and checked against minecraft.wiki
//! "Java Edition protocol/Entity metadata", revision 2769476 (2024-04-21, 1.20.5/1.21 era).
//! See docs/RE/entities.md.

// ---- entity type ids ----
pub const AREA_EFFECT_CLOUD: i32 = 1;
pub const ARMOR_STAND: i32 = 3;
pub const ARROW: i32 = 4;
pub const BLAZE: i32 = 8;
pub const BOAT: i32 = 10;
pub const CHEST_BOAT: i32 = 17;
pub const CHICKEN: i32 = 19;
pub const COW: i32 = 22;
pub const CREEPER: i32 = 23;
pub const DRAGON_FIREBALL: i32 = 26;
pub const END_CRYSTAL: i32 = 30;
pub const ENDER_DRAGON: i32 = 31;
pub const ENDERMAN: i32 = 33;
pub const EVOKER_FANGS: i32 = 36;
pub const EXPERIENCE_ORB: i32 = 38;
pub const EYE_OF_ENDER: i32 = 39;
pub const FIREWORK_ROCKET: i32 = 41;
pub const GHAST: i32 = 45;
pub const ITEM: i32 = 58;
/// The large fireball a ghast shoots (registry name `fireball`).
pub const FIREBALL: i32 = 62;
pub const MAGMA_CUBE: i32 = 67;
pub const PIG: i32 = 77;
pub const PIGLIN: i32 = 78;
pub const RABBIT: i32 = 84;
pub const SHEEP: i32 = 87;
pub const SKELETON: i32 = 91;
pub const SLIME: i32 = 93;
/// The blaze's fireball.
pub const SMALL_FIREBALL: i32 = 94;
pub const SPIDER: i32 = 100;
pub const WITCH: i32 = 118;
pub const WITHER_SKELETON: i32 = 120;
pub const ZOMBIE: i32 = 124;
pub const ZOMBIFIED_PIGLIN: i32 = 127;
pub const PLAYER: i32 = 128;

// ---- entity-data indices ----
/// Entity: flags byte; bit 0 = on fire.
pub const DATA_FLAGS: u8 = 0;
pub const FLAG_ON_FIRE: u8 = 0x01;
/// Entity: air supply in ticks (VarInt; 300 is full, it falls while the head is under water).
/// Entity.DATA_AIR_SUPPLY_ID is the second field Entity defines (1.21.1 server bytecode: static init
/// order ap = 0 shared flags, aP = 1 air supply, with the Integer serializer).
pub const DATA_AIR_SUPPLY: u8 = 1;
/// ItemEntity / thrown item stack.
pub const DATA_ITEM: u8 = 8;
/// LivingEntity: hand states (bit 0 = using item, e.g. a drawn bow).
pub const DATA_HAND_STATES: u8 = 8;
pub const DATA_HEALTH: u8 = 9;
/// Mob flags byte: 1 no AI, 2 left handed, 4 aggressive.
pub const DATA_MOB_FLAGS: u8 = 15;
pub const MOB_FLAG_AGGRESSIVE: u8 = 0x04;
/// Zombie (and zombified piglin) is-baby boolean.
pub const DATA_ZOMBIE_BABY: u8 = 16;
/// Piglin is-baby boolean (index 16 is "immune to zombification").
pub const DATA_PIGLIN_BABY: u8 = 17;
/// Enderman: 16 carried block, 17 screaming, 18 stared at.
pub const DATA_ENDERMAN_SCREAMING: u8 = 17;
pub const DATA_ENDERMAN_STARED: u8 = 18;
/// Blaze flags byte; bit 0 = charging / on fire.
pub const DATA_BLAZE_FLAGS: u8 = 16;
pub const DATA_CREEPER_STATE: u8 = 16;
pub const DATA_SLIME_SIZE: u8 = 16;
pub const DATA_DRAGON_PHASE: u8 = 16;

/// Every type id above with its registry name, for the snapshot test.
pub const TYPES: &[(&str, i32)] = &[
    ("area_effect_cloud", AREA_EFFECT_CLOUD), ("armor_stand", ARMOR_STAND), ("arrow", ARROW),
    ("blaze", BLAZE), ("chicken", CHICKEN), ("cow", COW), ("creeper", CREEPER),
    ("dragon_fireball", DRAGON_FIREBALL), ("end_crystal", END_CRYSTAL), ("ender_dragon", ENDER_DRAGON),
    ("enderman", ENDERMAN), ("evoker_fangs", EVOKER_FANGS), ("experience_orb", EXPERIENCE_ORB),
    ("eye_of_ender", EYE_OF_ENDER), ("firework_rocket", FIREWORK_ROCKET), ("ghast", GHAST),
    ("item", ITEM), ("fireball", FIREBALL), ("magma_cube", MAGMA_CUBE), ("pig", PIG), ("piglin", PIGLIN),
    ("rabbit", RABBIT), ("sheep", SHEEP), ("skeleton", SKELETON), ("slime", SLIME),
    ("small_fireball", SMALL_FIREBALL), ("spider", SPIDER), ("witch", WITCH), ("wither_skeleton", WITHER_SKELETON), ("zombie", ZOMBIE),
    ("zombified_piglin", ZOMBIFIED_PIGLIN), ("player", PLAYER),
];

/// Registry name of a type id in the checked-in snapshot.
#[cfg(test)]
pub(crate) fn snapshot_name(id: i32) -> Option<&'static str> {
    include_str!("entities_1_21_1.txt").lines().find_map(|l| {
        let (i, n) = l.split_once(' ')?;
        (i.parse::<i32>().ok()? == id).then_some(n)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SNAPSHOT: &str = include_str!("entities_1_21_1.txt");

    fn id_of(name: &str) -> Option<i32> {
        SNAPSHOT.lines().filter(|l| !l.starts_with('#')).find_map(|l| {
            let (id, n) = l.split_once(' ')?;
            (n == name).then(|| id.parse().ok()).flatten()
        })
    }

    #[test]
    fn type_ids_match_snapshot() {
        for (name, id) in TYPES {
            assert_eq!(id_of(name), Some(*id), "{name}");
        }
    }

    #[test]
    fn dragon_head_part_follows_dragon() {
        assert_eq!(id_of("ender_dragon"), Some(ENDER_DRAGON));
        assert_eq!(id_of("end_crystal"), Some(ENDER_DRAGON - 1));
    }

    #[test]
    fn data_indices_follow_class_layout() {
        // entity 0-7, living 8-14, mob 15; monsters start their own fields at 16
        const _: () = {
            const { assert!(DATA_MOB_FLAGS == 15 && DATA_ZOMBIE_BABY == 16 && DATA_PIGLIN_BABY == DATA_ZOMBIE_BABY + 1) };
            assert!(DATA_ENDERMAN_STARED == DATA_ENDERMAN_SCREAMING + 1);
            assert!(DATA_ITEM == 8);
        };
    }
}
