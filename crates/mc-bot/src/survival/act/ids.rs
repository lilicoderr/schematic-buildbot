//! 1.21.1 (protocol 767) play packet ids used only by survival actions; the ids shared with
//! building live in [`crate::data`]. Source: reports/packets.json of the server data generator.

pub const SB_CONTAINER_CLICK: i32 = 14;
pub const SB_CONTAINER_CLOSE: i32 = 15;
pub const SB_PLAYER_ACTION: i32 = 36;
pub const SB_SET_CARRIED_ITEM: i32 = 47;
pub const SB_SWING: i32 = 54;
pub const SB_USE_ITEM_ON: i32 = 56;
pub const SB_USE_ITEM: i32 = 57;

pub const CB_ADD_ENTITY: i32 = 1;
pub const CB_CONTAINER_CLOSE: i32 = 18;
pub const CB_CONTAINER_SET_CONTENT: i32 = 19;
pub const CB_CONTAINER_SET_DATA: i32 = 20;
pub const CB_CONTAINER_SET_SLOT: i32 = 21;
pub const CB_MOVE_ENTITY_POS: i32 = 46;
pub const CB_MOVE_ENTITY_POS_ROT: i32 = 47;
pub const CB_OPEN_SCREEN: i32 = 51;
pub const CB_GAME_EVENT: i32 = 34;
pub const CB_REMOVE_ENTITIES: i32 = 66;
pub const CB_SET_CARRIED_ITEM: i32 = 83;
pub const CB_SET_ENTITY_DATA: i32 = 88;
pub const CB_SET_HEALTH: i32 = 93;
pub const CB_SET_PASSENGERS: i32 = 95;
pub const CB_SET_TIME: i32 = 100;
pub const CB_TAKE_ITEM_ENTITY: i32 = 111;
pub const CB_TELEPORT_ENTITY: i32 = 112;

/// Every clientbound id the survival layer taps.
pub const TAPPED: &[i32] = &[
    CB_ADD_ENTITY, CB_GAME_EVENT, CB_CONTAINER_CLOSE, CB_CONTAINER_SET_CONTENT, CB_CONTAINER_SET_DATA, CB_CONTAINER_SET_SLOT,
    CB_MOVE_ENTITY_POS, CB_MOVE_ENTITY_POS_ROT, CB_OPEN_SCREEN, CB_REMOVE_ENTITIES, CB_SET_CARRIED_ITEM,
    CB_SET_ENTITY_DATA, CB_SET_HEALTH, CB_SET_PASSENGERS, CB_SET_TIME, CB_TAKE_ITEM_ENTITY, CB_TELEPORT_ENTITY,
];

/// Menu registry ids of the screens we can drive.
pub const MENU_CHEST_SINGLE: i32 = 2;
pub const MENU_CHEST_DOUBLE: i32 = 5;
pub const MENU_CRAFTING: i32 = 12;
pub const MENU_FURNACE: i32 = 14;

/// Entity type id of a dropped item.
pub const ENTITY_ITEM: i32 = crate::data::entities::ITEM;

/// The protocol these ids belong to.
pub const PROTOCOL: i32 = 767;
