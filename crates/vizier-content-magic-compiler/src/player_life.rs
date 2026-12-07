use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

use crate::{
    AbilityAst, EffectRecipient, EffectSpec, SourceTapCondition, TriggerConditionSpec,
    TriggerControllerScope, TriggerStep,
};

pub(crate) fn upkeep_unique_life_leader() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.intervening_condition = Some(TriggerConditionSpec::UniqueGreatestLifePlayerExists);
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::SetControllerToUniqueGreatestLifePlayer {
                recipient: EffectRecipient::Source,
            }],
        ),
        "trigger.upkeep_unique_greatest_life_controller",
        "continuous.set_controller_to_unique_greatest_life_player",
    )
}

pub(super) fn lose_current_total_on_entry() -> Program {
    let player = Register::new(0, ValueType::Player);
    let life = Register::new(1, ValueType::Int);
    let zero = Register::new(2, ValueType::Int);
    let nonnegative_life = Register::new(3, ValueType::Int);
    let signed_loss = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: life,
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![player],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: nonnegative_life,
                left: life,
                right: zero,
            },
            Operation::CheckedNegate {
                out: signed_loss,
                input: nonnegative_life,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, signed_loss],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use vizier_rules::{ActionKind, Operation, SelectorKind};

    #[test]
    fn unique_life_leader_control_compiles_across_card_identities() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (oracle_id, name) in [
            ("00000000-0000-4000-8000-000000000201", "First Nomad"),
            ("00000000-0000-4000-8000-000000000202", "Second Nomad"),
        ] {
            let source = format!(
                r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{G}}","type_line":"Creature — Ogre","oracle_text":"At the beginning of your upkeep, if a player has more life than each other player, the player with the most life gains control of this creature.","power":"2","toughness":"2","colors":["G"]}}"#
            );
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(name);
            let [ability] = compiled.abilities.as_slice() else {
                panic!("one triggered ability")
            };
            assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
            assert!(matches!(
                ability
                    .spec
                    .trigger
                    .as_ref()
                    .and_then(|trigger| trigger.intervening_condition.as_ref()),
                Some(crate::TriggerConditionSpec::UniqueGreatestLifePlayerExists)
            ));
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
                    ..
                }
            )));
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ForEach { operations, .. }
                    if operations.iter().any(|nested| matches!(
                        nested,
                        Operation::ApplyAction {
                            kind: ActionKind::CreateContinuousEffect,
                            ..
                        }
                    ))
            )));
            assert!(ability.condition_program.as_ref().is_some_and(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        Operation::Select {
                            selector: SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
                            ..
                        }
                    )
                })
            }));
            assert_eq!(
                ability
                    .continuous_programs
                    .iter()
                    .map(crate::decode_static_operation)
                    .collect::<Vec<_>>(),
                [Ok(crate::StaticOperation::SetCapturedController {
                    target_capture: 0,
                    controller_capture: 1,
                })]
            );
            assert!(
                ability
                    .program
                    .operations
                    .iter()
                    .chain(
                        ability
                            .condition_program
                            .iter()
                            .flat_map(|program| program.operations.iter())
                    )
                    .chain(
                        ability
                            .continuous_programs
                            .iter()
                            .flat_map(|program| program.operations.iter())
                    )
                    .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
            );
        }
    }
}
