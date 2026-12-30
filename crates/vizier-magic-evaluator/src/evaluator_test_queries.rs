//! Fixed query fixtures shared by evaluator contract tests.

use crate::RuntimeQueries;
use crate::state::{ObjectLocation, ObjectReference, TargetRef};
use vizier_content_magic::{AbilityDefId, BasicLandType, GrantedKeyword, PermanentType};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::RegionKind;

pub struct NoQueries;

pub struct OrderedPlayers(pub Vec<PlayerId>);

pub struct FixedStateQueries;

impl RuntimeQueries for NoQueries {
    fn activation_mana_colors_spent(&self) -> Option<i64> {
        Some(3)
    }

    #[cfg(test)]
    fn spell_cast_test(&self, _test: vizier_content_magic::CastTest) -> Option<bool> {
        Some(true)
    }

    #[cfg(test)]
    fn object_cast_test(
        &self,
        object: &ObjectReference,
        test: vizier_content_magic::CastTest,
    ) -> Option<bool> {
        if test.fact != vizier_content_magic::CastFact::SnowManaOfOwnColorSpent {
            return None;
        }
        let positive = *object == ObjectReference::Live(ObjectId::from_parts(31, 1));
        Some(positive != test.negated)
    }

    fn player_graveyard_card_count(&self, player: PlayerId) -> Option<i64> {
        match player {
            PlayerId(1) => Some(7),
            PlayerId(2) => Some(8),
            PlayerId(_) => None,
        }
    }

    fn active_player(&self) -> crate::RuntimeLookup<PlayerId> {
        crate::RuntimeLookup::Absent
    }

    fn current_object(&self, _object: &ObjectReference) -> crate::RuntimeLookup<ObjectReference> {
        crate::RuntimeLookup::Absent
    }

    fn immediate_successor(
        &self,
        _object: &ObjectReference,
    ) -> crate::RuntimeLookup<ObjectReference> {
        crate::RuntimeLookup::Absent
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
            ObjectReference::Live(object) if *object == ObjectId::from_parts(34, 1) => {
                Some(PlayerId(3))
            }
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        }
    }

    fn objects_above_source_by_card_type_count(
        &self,
        _source: &TargetRef,
        permanent_types: &[PermanentType],
        _next_only: bool,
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

    fn objects_in_region(&self, _region: ObjectLocation) -> Option<crate::RuntimeRegionObjects> {
        Some(crate::RuntimeRegionObjects::complete(vec![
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

    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        Some(self.players_in_turn_order())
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

    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        Some(self.players_in_turn_order())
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

thread_local! {
    static NAME_READS: std::cell::Cell<(u32, u32)> = const { std::cell::Cell::new((0, 0)) };
}

impl RuntimeQueries for FixedStateQueries {
    fn distinct_mana_costs(&self, objects: &[ObjectReference]) -> Option<i64> {
        (objects.len() != 1).then_some(i64::try_from(objects.len()).ok()?)
    }

    fn resolve_card_name(
        &self,
        hash: vizier_core::Hash256,
    ) -> Option<vizier_content_magic::CardNameId> {
        let (lookups, reads) = NAME_READS.get();
        NAME_READS.set((lookups + 1, reads));
        (hash.0 == [23; 32]).then(|| vizier_content_magic::CardNameId::from_index(7))
    }

    fn object_has_card_name(
        &self,
        object: &ObjectReference,
        name: vizier_content_magic::CardNameId,
    ) -> Option<bool> {
        let (lookups, reads) = NAME_READS.get();
        NAME_READS.set((lookups, reads + 1));
        let ObjectReference::Live(id) = object else {
            return None;
        };
        Some(name.index() == 7 && id.slot.is_multiple_of(2))
    }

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

    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        Some(self.players_in_turn_order())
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

#[test]
fn name_predicate_binds_once_and_reads_each_live_candidate_once() {
    use crate::{EvaluationError, RegisterFile, RuntimeValue, predicate};
    use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Register, ValueType};

    let names = ObjectPredicate::CardName(Box::new(vizier_core::Hash256([23; 32])));
    let objects = Register::new(0, ValueType::ObjectSet);
    for size in [50, 200, 800] {
        let mut registers = RegisterFile::new(1);
        let candidates: Vec<_> = (0..size)
            .map(|index| ObjectReference::Live(ObjectId::from_parts(index, 1)))
            .collect();
        let expected = candidates.iter().step_by(2).cloned().collect();
        registers.insert(objects.index, RuntimeValue::ObjectSet(candidates));
        NAME_READS.set((0, 0));
        let select = |predicate| {
            predicate::select(
                &FixedStateQueries,
                objects,
                predicate,
                &[],
                MAXIMUM_BOUNDED_ITEMS,
                &registers,
            )
        };
        assert_eq!(select(&names), Ok(RuntimeValue::ObjectSet(expected)));
        assert_eq!(NAME_READS.get(), (1, size));
        let unknown = ObjectPredicate::CardName(Box::new(vizier_core::Hash256([24; 32])));
        assert_eq!(
            select(&unknown),
            Err(EvaluationError::MissingPredicateQuery)
        );
        assert_eq!(NAME_READS.get(), (2, size));
    }
}

#[test]
fn distinct_mana_cost_query_delegates_and_refuses_missing_state() {
    use crate::{EvaluationError, RegisterFile, RuntimeValue, counter_query, int_value};
    use vizier_rules::{QueryKind, Register, ValueType};
    let objects = Register::new(0, ValueType::ObjectSet);
    let out = Register::new(1, ValueType::Int);
    let kind = QueryKind::DistinctManaCosts;
    let object = ObjectReference::Live(ObjectId::from_parts(1, 1));
    let mut registers = RegisterFile::new(2);
    registers.insert(
        0,
        RuntimeValue::ObjectSet(vec![object.clone(), object.clone()]),
    );
    assert_eq!(
        counter_query::evaluate(&FixedStateQueries, out, kind, &[objects], &mut registers),
        Ok(true)
    );
    assert_eq!(int_value(&registers, out.index), Ok(2));
    registers.insert(0, RuntimeValue::ObjectSet(vec![object]));
    assert_eq!(
        counter_query::evaluate(&FixedStateQueries, out, kind, &[objects], &mut registers),
        Err(EvaluationError::MissingStateQuery(kind))
    );
}

#[test]
fn cast_test_query_admits_snow_only_for_named_objects() {
    use crate::{EvaluationError, RegisterFile, RuntimeValue, evaluate_runtime_query};
    use vizier_content_magic::{CastFact, CastTest};
    use vizier_rules::{QueryKind, Register, ValueType};

    let object = Register::new(0, ValueType::Object);
    let code = Register::new(1, ValueType::Int);
    let out = Register::new(2, ValueType::Bool);
    let mut registers = RegisterFile::new(3);
    for negated in [false, true] {
        let test = CastTest {
            fact: CastFact::SnowManaOfOwnColorSpent,
            negated,
        };
        registers.insert(code.index, RuntimeValue::Int(i64::from(test.code())));
        for (id, positive) in [(31, true), (32, false)] {
            registers.insert(
                object.index,
                RuntimeValue::Object(ObjectReference::Live(ObjectId::from_parts(id, 1))),
            );
            assert_eq!(
                evaluate_runtime_query(
                    &NoQueries,
                    out,
                    QueryKind::ObjectCastTest,
                    &[object, code],
                    &mut registers
                ),
                Ok(())
            );
            assert_eq!(
                registers.get(out.index),
                Some(&RuntimeValue::Bool(positive != negated))
            );
        }
        assert_eq!(
            evaluate_runtime_query(
                &NoQueries,
                out,
                QueryKind::SpellCastTest,
                &[code],
                &mut registers
            ),
            Err(EvaluationError::UnsupportedOperation("cast test"))
        );
    }
    for raw in [-1, 74, i64::from(u16::MAX), i64::from(u16::MAX) + 1] {
        registers.insert(code.index, RuntimeValue::Int(raw));
        for (kind, inputs) in [
            (QueryKind::ObjectCastTest, vec![object, code]),
            (QueryKind::SpellCastTest, vec![code]),
        ] {
            assert_eq!(
                evaluate_runtime_query(&NoQueries, out, kind, &inputs, &mut registers),
                Err(EvaluationError::UnsupportedOperation("cast test"))
            );
        }
    }
    registers.insert(code.index, RuntimeValue::Int(0));
    assert_eq!(
        evaluate_runtime_query(
            &NoQueries,
            out,
            QueryKind::SpellCastTest,
            &[code],
            &mut registers
        ),
        Ok(())
    );
    assert_eq!(registers.get(out.index), Some(&RuntimeValue::Bool(true)));
}
