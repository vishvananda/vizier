pub(super) const SET_CARD_NAME_EFFECT: EffectKindId = EffectKindId(33);
pub(super) const PUMP_EFFECT: EffectKindId = EffectKindId(1);
pub(super) const SET_COLOR_EFFECT: EffectKindId = EffectKindId(2);
pub(super) const GRANT_KEYWORD_EFFECT: EffectKindId = EffectKindId(3);
pub(super) const REMOVE_KEYWORD_EFFECT: EffectKindId = EffectKindId(4);
pub(super) const SET_CONTROLLER_EFFECT: EffectKindId = EffectKindId(6);
// Effect kind 5 is retired: counter-bounded land types use the generic operations.
// Effect kind IDs 7, 8, 21, and 22 are retired animation encodings and remain reserved.
pub(super) const SET_BASE_POWER_TOUGHNESS_EFFECT: EffectKindId = EffectKindId(16);
pub(super) const SET_BASE_POWER_EFFECT: EffectKindId = EffectKindId(20);
pub(super) const CHANGE_CAPTURED_CARD_TYPES_EFFECT: EffectKindId = EffectKindId(23);
/// Adds a captured ability in the ability layer.
pub(super) const GRANTED_ABILITY_EFFECT: EffectKindId = EffectKindId(24);
/// Each unconditional grant contributes an independent instance (CR 113.2c).
pub(super) const GRANTED_ABILITY_INSTANCE_EFFECT: EffectKindId = EffectKindId(30);
pub(super) const LAND_TYPE_LANDWALK_EFFECT: EffectKindId = EffectKindId(25);
pub(super) const GRANT_SUPERTYPE_EFFECT: EffectKindId = EffectKindId(26);
pub(super) const REMOVE_SUPERTYPE_EFFECT: EffectKindId = EffectKindId(27);
pub(super) const SNOW_LAND_TYPE_LANDWALK_EFFECT: EffectKindId = EffectKindId(28);
pub(super) const SET_BASE_TOUGHNESS_EFFECT: EffectKindId = EffectKindId(29);
pub(super) const SUBSTITUTE_BASIC_LAND_TEXT_EFFECT: EffectKindId = EffectKindId(14);
pub(super) const SUBSTITUTE_COLOR_TEXT_EFFECT: EffectKindId = EffectKindId(15);
const SET_PLAINS_LAND_TYPE_EFFECT: EffectKindId = EffectKindId(9);
const SET_ISLAND_LAND_TYPE_EFFECT: EffectKindId = EffectKindId(10);
const SET_SWAMP_LAND_TYPE_EFFECT: EffectKindId = EffectKindId(11);
const SET_MOUNTAIN_LAND_TYPE_EFFECT: EffectKindId = EffectKindId(12);
const SET_FOREST_LAND_TYPE_EFFECT: EffectKindId = EffectKindId(13);

pub(super) const SET_COLORS_EFFECT: EffectKindId = EffectKindId(34);
