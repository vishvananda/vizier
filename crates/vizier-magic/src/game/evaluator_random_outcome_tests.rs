use std::collections::BTreeSet;

use vizier_content_magic::AbilityDefId;
use vizier_core::ObjectId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::{ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

#[test]
fn random_outcome_actions_preserve_typed_operands() {
    let ability = AbilityDefId::from_index(19);
    for repeating_life_stakes in [false, true] {
        let ability_input = Register::new(0, ValueType::Ability);
        let repeating_input = Register::new(1, ValueType::Bool);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![ability_input, repeating_input],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::CoreAction(
                ActionKind::ResolveRandomBinaryOutcome,
            )]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::ResolveRandomBinaryOutcome,
                    inputs: vec![ability_input, repeating_input],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };
        let mut builder = RulesetBuilder::default();
        builder.provide_capability(Capability::CoreAction(
            ActionKind::ResolveRandomBinaryOutcome,
        ));
        let ruleset = builder.freeze().expect("random outcome ruleset");
        assert_eq!(
            evaluate(
                &NoQueries,
                &ruleset,
                &program,
                vec![
                    RuntimeValue::Ability(ability),
                    RuntimeValue::Bool(repeating_life_stakes),
                ],
            ),
            Ok(vec![ProgramEffect::ResolveRandomBinaryOutcome {
                ability,
                repeating_life_stakes,
            }])
        );
    }

    let objects_input = Register::new(0, ValueType::ObjectSet);
    let change = Register::new(1, ValueType::CombatMembership);
    let object = crate::state::ObjectReference::Live(ObjectId::from_parts(23, 1));
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects_input],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ChangeCombatMembership,
        )]),
        operations: vec![
            Operation::ConstCombatMembership {
                out: change,
                value: vizier_rules::CombatMembershipKind::Remove,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChangeCombatMembership,
                inputs: vec![change, objects_input],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(ActionKind::ChangeCombatMembership));
    let ruleset = builder.freeze().expect("combat membership ruleset");
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::ObjectSet(vec![object.clone()])],
        ),
        Ok(vec![ProgramEffect::ChangeCombatMembership {
            kind: crate::game::combat_effect::MembershipChange::Remove,
            objects: vec![object],
        }])
    );
    assert!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Target(TargetRef::Player(
                vizier_core::PlayerId(1)
            ))]
        )
        .is_err(),
        "combat membership only accepts objects",
    );
    super::super::assert_coin_flip_life_stakes_contract();
}
