use std::collections::BTreeSet;

use vizier_core::ObjectId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, Operation, Program,
    ProgramKind, Register, RulesetBuilder, ValueType,
};

use super::{ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

#[test]
fn dying_creature_exile_replacement_emits_typed_runtime_effect() {
    crate::game::damage_death_rider_tests::death_rider_allows_regeneration_then_exiles_a_later_death_with_replay();
    let target = Register::new(0, ValueType::Target);
    let duration = Register::new(1, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateDyingCreatureExileReplacement,
        )]),
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDyingCreatureExileReplacement,
                inputs: vec![target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CoreAction(
        ActionKind::CreateDyingCreatureExileReplacement,
    ));
    let ruleset = ruleset.freeze().expect("ruleset");
    let object = ObjectId::from_parts(12, 1);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Target(TargetRef::Object(object))],
        ),
        Ok(vec![ProgramEffect::CreateDyingCreatureExileReplacement {
            target: TargetRef::Object(object),
            duration: DurationKind::UntilEndOfTurn,
        }])
    );
}
