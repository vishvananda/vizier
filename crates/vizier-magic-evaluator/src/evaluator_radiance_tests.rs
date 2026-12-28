use super::{
    EvaluationError, ManaColor, ObjectReference, Register, RegisterFile, RuntimeQueries,
    RuntimeValue, SelectorKind, TargetRef, select,
};
use crate::state::ObjectLocation;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::RegionKind;

struct Colors;
fn object(index: u32) -> ObjectReference {
    ObjectReference::Live(ObjectId::from_parts(index, 1))
}
fn colors(index: u32) -> &'static [ManaColor] {
    match index {
        1 => &[ManaColor::Red, ManaColor::Blue],
        2 => &[ManaColor::Red],
        3 => &[ManaColor::Blue, ManaColor::Green],
        4 => &[ManaColor::Green],
        5 | 6 => &[],
        _ => unreachable!(),
    }
}
impl RuntimeQueries for Colors {
    fn controlled_basic_land_count(
        &self,
        _player: PlayerId,
        _land_type: vizier_content_magic::BasicLandType,
    ) -> Option<i64> {
        None
    }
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
    fn player_life_total(&self, _player: PlayerId) -> Option<i64> {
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
    fn object_has_color(&self, object: &ObjectReference, color: ManaColor) -> Option<bool> {
        let ObjectReference::Live(id) = object else {
            return None;
        };
        Some(
            colors(
                (1..=6)
                    .find(|i| ObjectId::from_parts(*i, 1) == *id)
                    .unwrap(),
            )
            .contains(&color),
        )
    }
    fn target_has_colors(&self, target: &TargetRef, wanted: &[ManaColor]) -> Option<bool> {
        let TargetRef::Object(id) = target else {
            return None;
        };
        Some(wanted.iter().any(|color| {
            colors(
                (1..=6)
                    .find(|i| ObjectId::from_parts(*i, 1) == *id)
                    .unwrap(),
            )
            .contains(color)
        }))
    }
}

pub fn shared_color_is_nontransitive_colorless_is_not_a_color_and_bounds_are_enforced() {
    let objects = Register::new(0, vizier_rules::ValueType::ObjectSet);
    let target = Register::new(1, vizier_rules::ValueType::Target);
    let mut registers = RegisterFile::new(2);
    registers.insert(0, RuntimeValue::ObjectSet((1..=6).map(object).collect()));
    let run =
        |registers: &RegisterFile, maximum| select(&Colors, objects, target, maximum, registers);
    registers.insert(
        1,
        RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(1, 1))),
    );
    assert_eq!(
        run(&registers, 6),
        Ok(RuntimeValue::ObjectSet(vec![
            object(1),
            object(2),
            object(3)
        ]))
    );
    assert_eq!(
        run(&registers, 2),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 3,
            maximum: 2
        })
    );
    registers.insert(
        1,
        RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(5, 1))),
    );
    assert_eq!(
        run(&registers, 6),
        Ok(RuntimeValue::ObjectSet(vec![object(5)]))
    );
    assert_eq!(SelectorKind::ObjectsInSetTargetOrSharedColor.tag(), 39);
    assert_eq!(
        SelectorKind::from_tag(39),
        Some(SelectorKind::ObjectsInSetTargetOrSharedColor)
    );
    assert_eq!(SelectorKind::from_tag(u8::MAX), None);
}
