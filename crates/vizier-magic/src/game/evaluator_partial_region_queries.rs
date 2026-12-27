//! Unknown scalar queries stay unavailable in this partial-region fixture.
use super::*;
use crate::game::evaluator::{RuntimeQueries, RuntimeRegionObjects};

pub(super) struct PartialRegions(pub(super) RuntimeRegionObjects);

impl RuntimeQueries for PartialRegions {
    fn objects_in_region(&self, _: ObjectLocation) -> Option<RuntimeRegionObjects> {
        Some(self.0.clone())
    }
    fn region(&self, _: RegionKind, _: Option<PlayerId>) -> Option<ObjectLocation> {
        Some(ObjectLocation {
            region: RegionId::from_index(1),
            container: None,
        })
    }
    fn target_is_legal(&self, _: u32, _: &TargetRef) -> bool {
        false
    }
    fn object_controller(&self, _: &ObjectReference) -> Option<PlayerId> {
        None
    }
    fn object_owner(&self, _: &ObjectReference) -> Option<PlayerId> {
        None
    }
    fn target_owner(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        Some(self.players_in_turn_order())
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        vec![PlayerId(1), PlayerId(2)]
    }
    fn object_mana_value(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_toughness(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_chosen_basic_land_type(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_characteristic_count(&self, _: &ObjectReference, _: i64) -> Option<i64> {
        None
    }
    fn player_life_total(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn controlled_basic_land_count(&self, _: PlayerId, _: BasicLandType) -> Option<i64> {
        None
    }
    fn player_damage_this_turn(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn object_counter_count(&self, _: &TargetRef, _: i64) -> Option<i64> {
        None
    }
    fn creatures_died_this_turn(&self) -> Option<i64> {
        None
    }
    fn target_controller(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn target_power(&self, _: &TargetRef) -> Option<i64> {
        None
    }
}
