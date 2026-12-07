use super::super::tests::{FixedStateQueries, NoQueries};
use super::{
    EvaluationError, RegisterFile, RuntimeValue, evaluate_objects_sharing_attached_creature_type,
};
use crate::state::ObjectReference;
use vizier_core::ObjectId;
use vizier_rules::{Register, SelectorKind, ValueType};

pub(in crate::game) fn selects_the_attached_creature_and_creatures_sharing_its_type() {
    let aura = ObjectReference::Live(ObjectId::from_parts(30, 1));
    let host = ObjectReference::Live(ObjectId::from_parts(32, 1));
    let matching_creature = ObjectReference::Live(ObjectId::from_parts(31, 1));
    let unrelated_creature = ObjectReference::Live(ObjectId::from_parts(33, 1));
    let objects = Register::new(0, ValueType::ObjectSet);
    let source = Register::new(1, ValueType::Object);
    let mut registers = RegisterFile::new(2);
    registers.insert(
        objects.index,
        RuntimeValue::ObjectSet(vec![
            host.clone(),
            matching_creature.clone(),
            unrelated_creature,
        ]),
    );
    registers.insert(source.index, RuntimeValue::Object(aura));

    assert_eq!(
        evaluate_objects_sharing_attached_creature_type(
            &FixedStateQueries,
            SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
            objects,
            source,
            3,
            &registers,
        ),
        Ok(RuntimeValue::ObjectSet(vec![host, matching_creature])),
    );
}

pub(in crate::game) fn fails_when_the_attachment_relation_cannot_be_queried() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let source = Register::new(1, ValueType::Object);
    let mut registers = RegisterFile::new(2);
    registers.insert(objects.index, RuntimeValue::ObjectSet(Vec::new()));
    registers.insert(
        source.index,
        RuntimeValue::Object(ObjectReference::Live(ObjectId::from_parts(40, 1))),
    );

    assert_eq!(
        evaluate_objects_sharing_attached_creature_type(
            &NoQueries,
            SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
            objects,
            source,
            3,
            &registers,
        ),
        Err(EvaluationError::MissingSelectorQuery(
            SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject
        )),
    );
}
