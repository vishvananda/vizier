//! Fixed query fixtures shared by evaluator contract tests.

use super::super::RuntimeQueries;
use crate::state::{ObjectLocation, ObjectReference, TargetRef};
use vizier_content_magic::{AbilityDefId, BasicLandType, GrantedKeyword, PermanentType};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::RegionKind;

pub(in crate::game::evaluator) struct NoQueries;

pub(in crate::game::evaluator) struct OrderedPlayers(pub(in crate::game::evaluator) Vec<PlayerId>);

pub(in crate::game::evaluator) struct FixedStateQueries;

impl RuntimeQueries for NoQueries {
    fn active_player(&self) -> super::super::RuntimeLookup<PlayerId> {
        super::super::RuntimeLookup::Absent
    }

    fn current_object(
        &self,
        _object: &ObjectReference,
    ) -> super::super::RuntimeLookup<ObjectReference> {
        super::super::RuntimeLookup::Absent
    }

    fn immediate_successor(
        &self,
        _object: &ObjectReference,
    ) -> super::super::RuntimeLookup<ObjectReference> {
        super::super::RuntimeLookup::Absent
    }

    fn target_is_legal(&self, _target_spec: u32, _target: &TargetRef) -> bool {
        false
    }

    fn selected_legal_targets(&self, ability: AbilityDefId) -> Option<Vec<TargetRef>> {
        (ability == AbilityDefId::from_index(7)).then_some(vec![
            TargetRef::Object(ObjectId::from_parts(31, 1)),
            TargetRef::Player(PlayerId(2)),
        ])
    }

    fn object_controller(&self, object: &ObjectReference) -> Option<PlayerId> {
        match object {
            ObjectReference::Live(object) if *object == ObjectId::from_parts(31, 1) => {
                Some(PlayerId(1))
            }
            ObjectReference::Live(object) if *object == ObjectId::from_parts(32, 1) => {
                Some(PlayerId(2))
            }
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        }
    }

    fn objects_above_source_by_card_type_count(
        &self,
        _source: &TargetRef,
        permanent_types: &[PermanentType],
    ) -> Option<i64> {
        permanent_types
            .contains(&PermanentType::Creature)
            .then_some(3)
    }

    fn object_owner(&self, object: &ObjectReference) -> Option<PlayerId> {
        match object {
            ObjectReference::Live(object) if *object == ObjectId::from_parts(31, 1) => {
                Some(PlayerId(2))
            }
            ObjectReference::Live(object) if *object == ObjectId::from_parts(32, 1) => {
                Some(PlayerId(1))
            }
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        }
    }

    fn target_owner(&self, _target: &TargetRef) -> Option<PlayerId> {
        None
    }

    fn region(&self, _kind: RegionKind, _owner: Option<PlayerId>) -> Option<ObjectLocation> {
        None
    }

    fn objects_in_region(
        &self,
        _region: ObjectLocation,
    ) -> Option<super::super::RuntimeRegionObjects> {
        Some(super::super::RuntimeRegionObjects::complete(vec![
            ObjectReference::Live(ObjectId::from_parts(31, 1)),
            ObjectReference::Live(ObjectId::from_parts(32, 1)),
        ]))
    }

    fn object_has_permanent_type(
        &self,
        object: &ObjectReference,
        permanent_type: PermanentType,
    ) -> Option<bool> {
        Some(matches!(
            (object, permanent_type),
            (
                ObjectReference::Live(object),
                PermanentType::Creature
            ) if *object == ObjectId::from_parts(31, 1)
        ))
    }

    fn object_has_basic_land_type(
        &self,
        object: &ObjectReference,
        land_type: BasicLandType,
    ) -> Option<bool> {
        Some(matches!(
            (object, land_type),
            (
                ObjectReference::Live(object),
                BasicLandType::Swamp
            ) if *object == ObjectId::from_parts(32, 1)
        ))
    }

    fn object_has_keyword(
        &self,
        object: &ObjectReference,
        keyword: GrantedKeyword,
    ) -> Option<bool> {
        Some(matches!(
            (object, keyword),
            (ObjectReference::Live(object), GrantedKeyword::Flying)
                if *object == ObjectId::from_parts(31, 1)
        ))
    }

    fn object_is_token(&self, object: &ObjectReference) -> Option<bool> {
        Some(matches!(
            object,
            ObjectReference::Live(object) if *object == ObjectId::from_parts(32, 1)
        ))
    }

    fn object_has_subtype(&self, object: &ObjectReference, subtype: &str) -> Option<bool> {
        Some(matches!(
            object,
            ObjectReference::Live(object)
                if *object == ObjectId::from_parts(31, 1) && subtype == "Wall"
        ))
    }

    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        Vec::new()
    }

    fn object_mana_value(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }

    fn object_toughness(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }

    fn object_chosen_basic_land_type(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }

    fn object_characteristic_count(
        &self,
        _object: &ObjectReference,
        _selector: i64,
    ) -> Option<i64> {
        None
    }

    fn player_hand_size(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn player_life_total(&self, player: PlayerId) -> Option<i64> {
        match player {
            PlayerId(1) => Some(10),
            PlayerId(2 | 4) => Some(20),
            PlayerId(3) => Some(15),
            PlayerId(_) => None,
        }
    }

    fn controlled_basic_land_count(
        &self,
        _player: PlayerId,
        _land_type: BasicLandType,
    ) -> Option<i64> {
        None
    }

    fn player_damage_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn object_counter_count(&self, _target: &TargetRef, _counter_kind: i64) -> Option<i64> {
        None
    }

    fn creatures_died_this_turn(&self) -> Option<i64> {
        None
    }

    fn target_controller(&self, _target: &TargetRef) -> Option<PlayerId> {
        None
    }

    fn target_power(&self, target: &TargetRef) -> Option<i64> {
        match target {
            TargetRef::Object(object) if *object == ObjectId::from_parts(31, 1) => Some(3),
            TargetRef::Object(object)
                if *object == ObjectId::from_parts(32, 1)
                    || *object == ObjectId::from_parts(33, 1) =>
            {
                Some(1)
            }
            TargetRef::Player(_) | TargetRef::Team(_) | TargetRef::Object(_) => None,
        }
    }
}

impl RuntimeQueries for OrderedPlayers {
    fn target_is_legal(&self, _target_spec: u32, _target: &TargetRef) -> bool {
        false
    }

    fn object_controller(&self, _object: &ObjectReference) -> Option<PlayerId> {
        None
    }

    fn object_owner(&self, _object: &ObjectReference) -> Option<PlayerId> {
        None
    }

    fn target_owner(&self, _target: &TargetRef) -> Option<PlayerId> {
        None
    }

    fn region(&self, _kind: RegionKind, _owner: Option<PlayerId>) -> Option<ObjectLocation> {
        None
    }

    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        self.0.clone()
    }

    fn object_mana_value(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }

    fn object_toughness(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }

    fn object_chosen_basic_land_type(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }

    fn object_characteristic_count(
        &self,
        _object: &ObjectReference,
        _selector: i64,
    ) -> Option<i64> {
        None
    }

    fn player_hand_size(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn player_life_total(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn controlled_basic_land_count(
        &self,
        _player: PlayerId,
        _land_type: BasicLandType,
    ) -> Option<i64> {
        None
    }

    fn player_damage_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn object_counter_count(&self, _target: &TargetRef, _counter_kind: i64) -> Option<i64> {
        None
    }

    fn creatures_died_this_turn(&self) -> Option<i64> {
        None
    }

    fn target_controller(&self, _target: &TargetRef) -> Option<PlayerId> {
        None
    }

    fn target_power(&self, _target: &TargetRef) -> Option<i64> {
        None
    }
}

impl RuntimeQueries for FixedStateQueries {
    fn related_objects(
        &self,
        object: &ObjectReference,
        relation_kind: vizier_rules::ObjectRelationKind,
    ) -> Option<Vec<ObjectReference>> {
        if !matches!(
            relation_kind,
            vizier_rules::ObjectRelationKind::CombatOpponent
                | vizier_rules::ObjectRelationKind::CombatBandmate
                | vizier_rules::ObjectRelationKind::Attachment
        ) {
            return None;
        }
        Some(vec![
            object.clone(),
            ObjectReference::Live(ObjectId::from_parts(32, 1)),
        ])
    }

    fn attachment_information(&self, _source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        Some(vec![ObjectReference::Live(ObjectId::from_parts(32, 1))])
    }

    fn objects_share_creature_type(
        &self,
        left: &ObjectReference,
        right: &ObjectReference,
    ) -> Option<bool> {
        Some(matches!(
            (left, right),
            (
                ObjectReference::Live(left),
                ObjectReference::Live(right)
            ) if *left == ObjectId::from_parts(31, 1) && *right == ObjectId::from_parts(32, 1)
        ))
    }

    fn target_is_legal(&self, _target_spec: u32, _target: &TargetRef) -> bool {
        false
    }

    fn object_controller(&self, _object: &ObjectReference) -> Option<PlayerId> {
        None
    }

    fn object_owner(&self, _object: &ObjectReference) -> Option<PlayerId> {
        Some(PlayerId(5))
    }

    fn target_owner(&self, _target: &TargetRef) -> Option<PlayerId> {
        None
    }

    fn region(&self, _kind: RegionKind, _owner: Option<PlayerId>) -> Option<ObjectLocation> {
        None
    }

    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        Vec::new()
    }

    fn object_mana_value(&self, _object: &ObjectReference) -> Option<i64> {
        Some(4)
    }

    fn object_toughness(&self, _object: &ObjectReference) -> Option<i64> {
        Some(5)
    }

    fn object_chosen_basic_land_type(&self, _object: &ObjectReference) -> Option<i64> {
        Some(i64::from(BasicLandType::Swamp.runtime_bit()))
    }

    fn object_characteristic_count(&self, _object: &ObjectReference, selector: i64) -> Option<i64> {
        (selector == 1).then_some(12)
    }

    fn player_hand_size(&self, _player: PlayerId) -> Option<i64> {
        Some(6)
    }

    fn player_life_total(&self, _player: PlayerId) -> Option<i64> {
        Some(13)
    }

    fn controlled_basic_land_count(
        &self,
        _player: PlayerId,
        land_type: BasicLandType,
    ) -> Option<i64> {
        (land_type == BasicLandType::Swamp).then_some(7)
    }

    fn player_damage_this_turn(&self, _player: PlayerId) -> Option<i64> {
        Some(8)
    }

    fn player_damage_by_permanent_type_this_turn(
        &self,
        _player: PlayerId,
        permanent_type: PermanentType,
    ) -> Option<i64> {
        (permanent_type == PermanentType::Artifact).then_some(8)
    }

    fn object_counter_count(&self, _target: &TargetRef, counter_kind: i64) -> Option<i64> {
        (counter_kind == i64::from(BasicLandType::Swamp.runtime_bit())).then_some(9)
    }

    fn creatures_died_this_turn(&self) -> Option<i64> {
        Some(10)
    }

    fn target_controller(&self, _target: &TargetRef) -> Option<PlayerId> {
        Some(PlayerId(4))
    }

    fn target_power(&self, _target: &TargetRef) -> Option<i64> {
        Some(11)
    }
}
