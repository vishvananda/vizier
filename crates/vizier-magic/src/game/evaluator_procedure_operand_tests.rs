use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActionKind, ActionSuspension, Capability, Operation, Program, ProgramKind, Register,
    RulesetBuilder,
};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RuntimeValue, evaluate, tests::NoQueries,
};
use crate::state::TargetRef;

fn run(kind: ActionKind, values: Vec<RuntimeValue>) -> Result<Vec<ProgramEffect>, EvaluationError> {
    let contract = kind.contract();
    let inputs = contract
        .inputs
        .iter()
        .enumerate()
        .map(|(index, kind)| Register::new(u16::try_from(index).unwrap(), *kind))
        .collect::<Vec<_>>();
    let mut capabilities = contract
        .required_capabilities
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    capabilities.insert(Capability::CoreAction(kind));
    let mut builder = RulesetBuilder::default();
    for capability in &capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().unwrap();
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: inputs.clone(),
        captures: vec![],
        required_capabilities: capabilities,
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs,
                continuation_slot: (contract.suspension != ActionSuspension::Never).then_some(0),
                item_bound: 4,
            },
            Operation::Return,
        ],
    };
    evaluate(&NoQueries, &ruleset, &program, values)
}

#[test]
fn aura_return_decodes_nonempty_color_masks() {
    for tag in [i64::MIN, -1, 0, 1, 2, 3, 255, i64::MAX] {
        let result = run(
            ActionKind::AuraReturn,
            vec![
                RuntimeValue::Object(crate::state::ObjectReference::Live(ObjectId::from_parts(
                    17, 1,
                ))),
                RuntimeValue::Int(tag),
            ],
        );
        assert_eq!(result.is_ok(), matches!(tag, 1 | 2));
    }
    let target = TargetRef::Object(ObjectId::from_parts(31, 1));
    let player = PlayerId(2);
    for mask in [1, 2, 3, 8, 31, 0, -1, 32, 256, i64::MAX] {
        let actual = run(
            ActionKind::ReturnTargetAndOwnedAurasToOwnersHands,
            vec![
                RuntimeValue::Target(target.clone()),
                RuntimeValue::Player(player),
                RuntimeValue::Int(mask),
            ],
        );
        if (1..=31).contains(&mask) {
            assert_eq!(
                actual,
                Ok(vec![ProgramEffect::CoreAction(
                    CoreActionEffect::ReturnTargetAndOwnedAurasToOwnersHands {
                        target: target.clone(),
                        player,
                        colors: vizier_content_magic::ColorSet::from_bits(
                            u8::try_from(mask).unwrap()
                        )
                        .unwrap(),
                    }
                )])
            );
        } else {
            assert_eq!(actual, Err(EvaluationError::InvalidColorMask(mask)));
        }
    }
}

#[test]
fn named_consultation_count_preserves_nonnegative_evaluated_domain() {
    let player = PlayerId(2);
    let name = vizier_content_magic::CardNameId::from_index(7);
    for count in [0, 1, 2, 6, 8, i64::from(u32::MAX) + 1, i64::MAX] {
        assert_eq!(
            run(
                ActionKind::ConsultLibraryForNamedCard,
                vec![
                    RuntimeValue::Player(player),
                    RuntimeValue::CardName(name),
                    RuntimeValue::Int(count),
                ]
            ),
            Ok(vec![ProgramEffect::ConsultLibraryForNamedCard {
                player,
                name,
                initial_exile: u64::try_from(count).unwrap(),
            }])
        );
    }
    for count in [-1, i64::MIN] {
        assert_eq!(
            run(
                ActionKind::ConsultLibraryForNamedCard,
                vec![
                    RuntimeValue::Player(player),
                    RuntimeValue::CardName(name),
                    RuntimeValue::Int(count),
                ]
            ),
            Err(EvaluationError::InvalidActionCount(count))
        );
    }
}

#[test]
fn random_hand_modes_decode_dynamic_operands_without_aliasing_choices() {
    let player = PlayerId(2);
    for (mode, effect) in [
        (
            1,
            CoreActionEffect::RevealHandAndDiscardRandomCreature { player },
        ),
        (
            2,
            CoreActionEffect::RevealRandomHandCardForConditionalLife { player },
        ),
        (3, CoreActionEffect::RandomHandOwnershipExchange { player }),
    ] {
        assert_eq!(
            run(
                ActionKind::RandomHandProcedure,
                vec![RuntimeValue::Player(player), RuntimeValue::Int(mode)]
            ),
            Ok(vec![ProgramEffect::CoreAction(effect)])
        );
    }
    for mode in [-1, 0, 4, 257, i64::MAX] {
        assert_eq!(
            run(
                ActionKind::RandomHandProcedure,
                vec![RuntimeValue::Player(player), RuntimeValue::Int(mode)]
            ),
            Err(EvaluationError::UnsupportedAction(
                ActionKind::RandomHandProcedure
            ))
        );
    }
}

#[test]
fn linked_exile_modes_decode_dynamic_operands_and_reject_unknown_tags() {
    crate::game::linked_target_exile::assert_support();
    crate::state::imprint::tests::linked_exile_refuses_another_group_or_copied_ability_origin();
    let target = TargetRef::Object(ObjectId::from_parts(31, 1));
    for (mode, effect) in [
        (
            1,
            ProgramEffect::RetainExiledTargetForSource {
                target: target.clone(),
            },
        ),
        (
            2,
            ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps {
                target: target.clone(),
                include_attached_auras_and_untap_release: true,
                require_live_source: false,
            },
        ),
        (
            3,
            ProgramEffect::SacrificeSourceAndReturnLinkedExiles {
                target: target.clone(),
            },
        ),
        (
            4,
            ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps {
                target: target.clone(),
                include_attached_auras_and_untap_release: false,
                require_live_source: false,
            },
        ),
        (
            5,
            ProgramEffect::CoreAction(CoreActionEffect::TransformThroughExile {
                target: target.clone(),
                under_owner: false,
            }),
        ),
    ] {
        assert_eq!(
            run(
                ActionKind::ManageLinkedExile,
                vec![
                    RuntimeValue::Target(target.clone()),
                    RuntimeValue::Int(mode)
                ]
            ),
            Ok(vec![effect])
        );
    }
    assert_eq!(
        run(
            ActionKind::ManageLinkedExile,
            vec![RuntimeValue::Target(target.clone()), RuntimeValue::Int(6)]
        ),
        Ok(vec![ProgramEffect::ImprintExiledTarget {
            target: target.clone()
        }]),
    );
    assert_eq!(
        run(
            ActionKind::ManageLinkedExile,
            vec![RuntimeValue::Target(target.clone()), RuntimeValue::Int(7)]
        ),
        Ok(vec![
            ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps {
                target: target.clone(),
                include_attached_auras_and_untap_release: false,
                require_live_source: true,
            }
        ]),
    );
    assert_eq!(
        run(
            ActionKind::ManageLinkedExile,
            vec![RuntimeValue::Target(target.clone()), RuntimeValue::Int(8)]
        ),
        Ok(vec![ProgramEffect::ReturnChampion {
            target: target.clone()
        }])
    );
    assert_eq!(
        run(
            ActionKind::ManageLinkedExile,
            vec![RuntimeValue::Target(target.clone()), RuntimeValue::Int(9)]
        ),
        Ok(vec![ProgramEffect::Champion {
            source: target.clone(),
            chosen: vec![crate::state::ObjectReference::Live(ObjectId::from_parts(
                31, 1
            ))]
        }])
    );
    assert_eq!(
        run(
            ActionKind::ManageLinkedExile,
            vec![
                RuntimeValue::Target(TargetRef::Player(PlayerId(1))),
                RuntimeValue::Int(9)
            ]
        ),
        Err(EvaluationError::InvalidObjectReference)
    );
    for (mode, effect) in [
        (
            10,
            ProgramEffect::ExileGroupUntilNextEndStep {
                target: target.clone(),
            },
        ),
        (
            11,
            ProgramEffect::ReturnDelayedExileGroup {
                target: target.clone(),
            },
        ),
        (
            12,
            ProgramEffect::CoreAction(CoreActionEffect::TransformThroughExile {
                target: target.clone(),
                under_owner: true,
            }),
        ),
    ] {
        assert_eq!(
            run(
                ActionKind::ManageLinkedExile,
                vec![
                    RuntimeValue::Target(target.clone()),
                    RuntimeValue::Int(mode)
                ]
            ),
            Ok(vec![effect])
        );
    }
    for mode in [-1, 0, 13, 257, i64::MAX] {
        assert_eq!(
            run(
                ActionKind::ManageLinkedExile,
                vec![
                    RuntimeValue::Target(target.clone()),
                    RuntimeValue::Int(mode)
                ]
            ),
            Err(EvaluationError::UnsupportedAction(
                ActionKind::ManageLinkedExile
            ))
        );
    }
}

fn resources(mode: i64, parameter: i64) -> Result<Vec<ProgramEffect>, EvaluationError> {
    run(
        ActionKind::EachPlayerResourceSequence,
        vec![
            RuntimeValue::PlayerSet(vec![PlayerId(2), PlayerId(1)]),
            RuntimeValue::Int(mode),
            RuntimeValue::Int(parameter),
            RuntimeValue::Player(PlayerId(2)),
        ],
    )
}

#[test]
fn resource_modes_validate_dynamic_parameters_without_narrowing_ir_counts() {
    let players = vec![PlayerId(2), PlayerId(1)];
    for parameter in [2, 3, 65_536, i64::MAX] {
        assert_eq!(
            resources(1, parameter),
            Ok(vec![ProgramEffect::CoreAction(
                CoreActionEffect::LoseLifeDiscardAndSacrificeFraction {
                    players: players.clone(),
                    divisor: parameter
                }
            )])
        );
        assert_eq!(
            resources(2, parameter),
            Ok(vec![ProgramEffect::CoreAction(
                CoreActionEffect::EachPlayerMayDiscardUpToThenDamage {
                    players: players.clone(),
                    maximum: parameter,
                    controller: PlayerId(2)
                }
            )])
        );
    }
    assert_eq!(
        resources(3, 0),
        Ok(vec![ProgramEffect::CoreAction(
            CoreActionEffect::CoordinatedLandSelection {
                players: players.clone(),
                controller: PlayerId(2)
            }
        )])
    );
    assert_eq!(
        resources(4, 0),
        Ok(vec![ProgramEffect::CoreAction(
            CoreActionEffect::EachPlayerMayPutPermanentFromHand {
                players: players.clone(),
                controller: PlayerId(2)
            }
        )])
    );
    for parameter in [0, 20, i64::MAX] {
        assert_eq!(
            resources(5, parameter),
            Ok(vec![ProgramEffect::CoreAction(
                CoreActionEffect::OptionalTopCardAnte {
                    players: players.clone(),
                    life_total: parameter,
                }
            )])
        );
    }
    for (mode, parameter) in [
        (0, 0),
        (6, 0),
        (257, 0),
        (1, 0),
        (1, -1),
        (2, -1),
        (3, 1),
        (4, 1),
        (5, -1),
    ] {
        assert_eq!(
            resources(mode, parameter),
            Err(EvaluationError::UnsupportedAction(
                ActionKind::EachPlayerResourceSequence
            ))
        );
    }
}
