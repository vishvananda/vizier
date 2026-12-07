use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, HandLibraryTransfer, IR_VERSION,
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind,
    Register, SelectorKind, ValueType,
};

use crate::{
    AbilityAst, AbilityKind, EffectSpec, HandResetDraw, HandResetMovement, HandShufflePlayers,
    NumberExpr, NumberVariable,
};

pub(super) fn validate_ast(ast: &AbilityAst) -> Result<(), &'static str> {
    let composed_effects = match ast {
        AbilityAst::ActivatedEffects { effects, .. }
        | AbilityAst::TriggeredEffects { effects, .. } => Some(effects.as_slice()),
        AbilityAst::SpellEffects(spell) => Some(spell.effects.as_slice()),
        _ => None,
    };
    let invalid = composed_effects.is_some_and(|effects| {
        effects.iter().any(|effect| match effect {
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Constant(count),
                ..
            })
            | EffectSpec::ResetHands {
                draw: HandResetDraw::Fixed(count),
                ..
            } => !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(count),
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Variable(NumberVariable::Star) | NumberExpr::Add(_, _),
                ..
            }) => true,
            _ => false,
        })
    });
    if invalid {
        Err("draw count is outside the bounded item limit")
    } else {
        Ok(())
    }
}

pub(crate) fn shuffle_hands_then_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::ResetHands {
                players: HandShufflePlayers::All,
                movement: HandResetMovement::ShuffleIntoLibrary {
                    include_graveyard: false,
                },
                draw: HandResetDraw::MovedFromHand,
            }],
            None,
        ),
        "hand.each_player_shuffle_hand_then_draw",
        "hand.shuffle_hand_then_draw",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    match effect {
        EffectSpec::ResetHands {
            players: HandShufflePlayers::AbilityController,
            movement: HandResetMovement::Discard,
            draw: HandResetDraw::MovedFromHandPlus(bonus_draws),
        } => vizier_rules::hand_discard_restock_program(
            if kind == AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
            *bonus_draws,
        ),
        EffectSpec::ResetHands {
            players: HandShufflePlayers::All,
            movement: HandResetMovement::Discard,
            draw: HandResetDraw::Fixed(count),
        } => Some(discard_then_draw_program(*count)),
        EffectSpec::ResetHands {
            players: HandShufflePlayers::All,
            movement:
                HandResetMovement::ShuffleIntoLibrary {
                    include_graveyard: true,
                },
            draw: HandResetDraw::Fixed(count),
        } => Some(shuffle_then_draw_program(*count)),
        EffectSpec::ResetHands {
            players,
            movement:
                HandResetMovement::ShuffleIntoLibrary {
                    include_graveyard: false,
                },
            draw: HandResetDraw::MovedFromHand,
        } => Some(shuffle_hand_then_draw_program(*players, kind)),
        _ => None,
    }
}

const HAND_PLAYERS: Register = Register::new(1, ValueType::PlayerSet);

fn hand_transfer_prefix(mode: HandLibraryTransfer, parameters: &[Register]) -> [Operation; 3] {
    let operand = Register::new(2, ValueType::Int);
    let mut inputs = vec![HAND_PLAYERS, operand];
    inputs.extend_from_slice(parameters);
    [
        Operation::Select {
            out: HAND_PLAYERS,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: Vec::new(),
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: operand,
            value: i64::from(mode.tag()),
        },
        Operation::ApplyAction {
            kind: ActionKind::MoveHandsToLibraries,
            inputs,
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
    ]
}

fn shuffle_hand_then_draw_program(players: HandShufflePlayers, kind: AbilityKind) -> Program {
    let parameters = match players {
        HandShufflePlayers::All => Vec::new(),
        HandShufflePlayers::AbilityController => vec![Register::new(0, ValueType::Player)],
    };
    let operations = hand_transfer_prefix(HandLibraryTransfer::HandWithRestock, &parameters)
        .into_iter()
        .chain([Operation::Return])
        .collect();
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::MoveHandsToLibraries),
        ]),
        operations,
    }
}

fn shuffle_then_draw_program(count_value: i64) -> Program {
    let player = Register::new(3, ValueType::Player);
    let count = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::MoveHandsToLibraries),
            Capability::CoreAction(ActionKind::ShuffleLibrary),
        ]),
        operations: hand_transfer_prefix(HandLibraryTransfer::HandAndGraveyard, &[])
            .into_iter()
            .chain([
                Operation::ConstInt {
                    out: count,
                    value: count_value,
                },
                Operation::ForEach {
                    collection: HAND_PLAYERS,
                    item: player,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![Operation::ApplyAction {
                        kind: ActionKind::ShuffleLibrary,
                        inputs: vec![player],
                        continuation_slot: None,
                        item_bound: MAXIMUM_BOUNDED_ITEMS,
                    }],
                },
                Operation::ForEach {
                    collection: HAND_PLAYERS,
                    item: player,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        inputs: vec![player, count],
                    }],
                },
                Operation::Return,
            ])
            .collect(),
    }
}

fn discard_then_draw_program(count_value: i64) -> Program {
    let players = Register::new(0, ValueType::PlayerSet);
    let player = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::DiscardHands),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: count,
                value: count_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::DiscardHands,
                inputs: vec![players],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: players,
                item: player,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, count],
                }],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use vizier_rules::{ActionKind, HandLibraryTransfer, Operation, ProposalKind, SelectorKind};

    use crate::{
        AbilityAst, EffectSpec, HandResetDraw, HandResetMovement, HandShufflePlayers,
        TargetSpecControllerRelation, TargetSpecPredicate, compile_oracle_fixture, default_ruleset,
    };

    #[test]
    fn discard_reset_composes_player_selection_discard_and_draw() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000167","name":"Any Wheel","layout":"normal","mana_cost":"{2}{R}","type_line":"Sorcery","oracle_text":"Each player discards their hand, then draws seven cards.","colors":["R"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("discard reset");
        assert_eq!(
            compiled.abilities[0].spec.effects,
            [EffectSpec::ResetHands {
                players: HandShufflePlayers::All,
                movement: HandResetMovement::Discard,
                draw: HandResetDraw::Fixed(7),
            }]
        );
        let operations = &compiled.abilities[0].program.operations;

        assert!(operations.iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::PlayersInTurnOrder,
                ..
            }
        )));
        assert!(operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DiscardHands,
                ..
            }
        )));
        assert!(operations.iter().any(|operation| matches!(
            operation,
            Operation::ForEach { operations, .. }
                if matches!(operations.as_slice(), [Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }])
        )));
        assert!(
            !operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
    }

    #[test]
    fn shuffle_reset_compiles_without_card_identity() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Any Twist","layout":"normal","mana_cost":"{2}{U}","type_line":"Sorcery","oracle_text":"Each player shuffles their hand and graveyard into their library, then draws seven cards. (Then put Any Twist into its owner's graveyard.)","colors":["U"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("shuffle reset");

        assert!(matches!(
            compiled.abilities[0].ast,
            AbilityAst::SpellEffects(ref spec)
                if matches!(
                    spec.effects.as_slice(),
                    [EffectSpec::ResetHands {
                        players: HandShufflePlayers::All,
                        movement: HandResetMovement::ShuffleIntoLibrary { include_graveyard: true },
                        draw: HandResetDraw::Fixed(7),
                    }]
                )
        ));
        let operations = &compiled.abilities[0].program.operations;
        assert!(operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::MoveHandsToLibraries,
                ..
            }
        )));
        assert!(operations.windows(2).any(|pair| matches!(
            pair,
            [Operation::ForEach { operations: shuffle, .. }, Operation::ForEach { operations: draw, .. }]
                if matches!(shuffle.as_slice(), [Operation::ApplyAction { kind: ActionKind::ShuffleLibrary, .. }])
                    && matches!(draw.as_slice(), [Operation::ProposeEvent { kind: ProposalKind::Draw, .. }])
        )));
        assert!(
            !operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
        let winds = compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Any Winds","layout":"normal","mana_cost":"{1}{R}","type_line":"Sorcery","oracle_text":"Each player shuffles the cards from their hand into their library, then draws that many cards.","colors":["R"]}"#,
            &ruleset,
        )
        .expect("hand-only shuffle");
        let operations = &winds.abilities[0].program.operations;
        assert!(matches!(
            operations.as_slice(),
            [
                Operation::Select { selector: SelectorKind::PlayersInTurnOrder, .. },
                Operation::ConstInt { value, .. },
                Operation::ApplyAction { kind: ActionKind::MoveHandsToLibraries, .. },
                Operation::Return,
            ] if *value == i64::from(HandLibraryTransfer::HandWithRestock.tag())
        ));
        assert!(
            operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        );
        let energy = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000302","name":"Any Energy Tap","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Tap target untapped creature you control. If you do, add an amount of {C} equal to that creature's mana value.","colors":["U"]}"#,
            &ruleset,
        )
        .expect("tap for mana value");
        let ability = &energy.abilities[0];
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::UntappedCreatureControlledBy(
                TargetSpecControllerRelation::SourceController,
            )
        );
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::TapTargetForManaValue,
                ..
            }
        )));
    }
}

#[cfg(test)]
mod receipt_restock_tests {
    use super::*;

    #[test]
    fn controller_discard_restock_uses_the_exact_bounded_typed_plan() {
        for bonus in [0_u16, 1, 2] {
            let effect = EffectSpec::ResetHands {
                players: HandShufflePlayers::AbilityController,
                movement: HandResetMovement::Discard,
                draw: HandResetDraw::MovedFromHandPlus(bonus),
            };
            let actual = lower_effect(&effect, AbilityKind::Activated).expect("bounded plan");
            assert_eq!(
                actual,
                vizier_rules::hand_discard_restock_program(ProgramKind::Resolution, bonus).unwrap()
            );
            assert_eq!(
                vizier_rules::hand_restock_plan(&actual),
                Some(vizier_rules::HandRestockPlan::DiscardControllerHand { bonus_draws: bonus })
            );
        }
        let invalid = EffectSpec::ResetHands {
            players: HandShufflePlayers::All,
            movement: HandResetMovement::Discard,
            draw: HandResetDraw::MovedFromHandPlus(1),
        };
        assert!(lower_effect(&invalid, AbilityKind::Activated).is_none());
    }

    #[test]
    fn printed_flamecaller_full_card_compiles_and_renders_all_three_loyalty_abilities() {
        let face: serde_json::Value =
            serde_json::from_str(include_str!("testdata/flamecaller-v240-face.json")).unwrap();
        assert_eq!(face["schema_version"], 240);
        let printed: oracle_ir_grammar::model::ir::Card =
            serde_json::from_value(face["readings"][0]["card"].clone()).unwrap();
        assert_eq!(
            printed.schema_version,
            oracle_ir_grammar::model::ir::SCHEMA_VERSION
        );
        oracle_ir_grammar::model::validate::card(&printed).expect("valid pinned face AST");
        let raw = serde_json::to_string(&face["source"]).unwrap();
        let normalized = crate::decode_scryfall_json_line(&raw).expect("canonical printed source");
        let source = serde_json::to_string(&normalized).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let card = compiler
            .compile_json_line(&source, &crate::default_ruleset().unwrap())
            .expect("complete pinned source");
        let restock = card
            .abilities
            .iter()
            .find(|a| {
                matches!(
                    a.spec.effects.as_slice(),
                    [EffectSpec::ResetHands {
                        draw: HandResetDraw::MovedFromHandPlus(1),
                        ..
                    }]
                )
            })
            .expect("zero ability");
        assert_eq!(
            vizier_rules::hand_restock_plan(&restock.program),
            Some(vizier_rules::HandRestockPlan::DiscardControllerHand { bonus_draws: 1 })
        );
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&card)).expect("complete source evidence");
        let bytes = compiler
            .compile_cardpack_artifact(&source, &evidence)
            .expect("catalog admission");
        let pack = crate::load_cardpack(&bytes).unwrap();
        let rendered =
            crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::Standard)
                .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).unwrap(),
            "+1: Create two 3/1 red Elemental creature tokens with haste. Exile them at the beginning of the next end step.\n0: Discard all the cards in your hand, then draw that many cards plus one.\n−X: Chandra deals X damage to each creature."
        );
    }
}
