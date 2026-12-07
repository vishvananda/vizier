use std::collections::BTreeSet;

use vizier_content_magic::AbilityDefId;
use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ScheduleBoundaryKind, ValueType,
};

use super::tests::NoQueries;
use super::{ProgramEffect, RuntimeValue, evaluate};

#[test]
fn cancellable_schedule_actions_preserve_player_boundary_and_cost() {
    let ability_register = Register::new(0, ValueType::Ability);
    let player_register = Register::new(1, ValueType::Player);
    let boundary_register = Register::new(2, ValueType::ScheduleBoundary);
    let cost_register = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![ability_register, player_register],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ScheduleCancellableProgram,
        )]),
        operations: vec![
            Operation::ConstScheduleBoundary {
                out: boundary_register,
                value: ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::Draw),
            },
            Operation::ConstInt {
                out: cost_register,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleCancellableProgram,
                inputs: vec![
                    ability_register,
                    boundary_register,
                    player_register,
                    cost_register,
                ],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CoreAction(
        ActionKind::ScheduleCancellableProgram,
    ));
    let ruleset = ruleset.freeze().expect("ruleset");
    let ability = AbilityDefId::from_index(7);
    let player = PlayerId(2);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Ability(ability), RuntimeValue::Player(player)],
        ),
        Ok(vec![ProgramEffect::ScheduleCancellableProgram {
            ability,
            boundary: ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::Draw),
            payer: player,
            cost: 1,
            captures: Vec::new(),
        }])
    );
}
