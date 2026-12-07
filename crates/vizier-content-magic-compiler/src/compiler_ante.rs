use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, RegionKind, Register,
    SelectorKind, ValueType,
};

#[cfg(test)]
use crate::CardDeckRestriction;
use crate::ability_spec::one;
use crate::{
    AbilityAst, EffectPlayer, EffectRecipient, EffectSpec, NumberExpr, ObjectSetSelector,
    RandomHandProcedureKind, ResolutionObjectOwnerSpec, ResolutionObjectSpec,
    ResolutionPaymentCostSpec, ResolutionPaymentSpec, ResourceSequenceKind,
    TargetSpecControllerRelation, TargetSpecOwnerRelation, TargetSpecPredicate,
    ZoneMoveDestination, ZoneMovePlacement,
};

#[cfg(any(test, feature = "oracle-grammar"))]
pub(super) fn matches_deck_restriction_source(card_name: &str, clause: &str) -> bool {
    clause
        .strip_prefix("Remove ")
        .and_then(|text| {
            text.strip_suffix(" from your deck before playing if you're not playing for ante.")
        })
        .is_some_and(|source| source == "this card" || source == card_name)
}

pub(super) fn target_pay_life_or_exchange_random_hand(
    mut activation: crate::ActivationSpec,
    life: u16,
) -> (AbilityAst, &'static str, &'static str) {
    activation.resolution_payment = Some(Box::new(ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::Life { amount: life },
        payer: crate::TriggerPlayer::TargetPlayer { target_group: 1 },
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: vec![EffectSpec::RandomHandProcedure {
            recipient: EffectRecipient::Target,
            kind: RandomHandProcedureKind::RevealRandomCardAndExchangeOwnership,
        }],
    }));
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: vec![one(TargetSpecPredicate::OpponentPlayer)],
            mode_choice: None,
            effects: Vec::new(),
            duration: None,
        },
        "activated.target_may_pay_life_or_random_hand_exchange",
        "ante.target_may_pay_life_or_random_hand_exchange",
    )
}

pub(crate) fn target_ante_or_flip(
    mut activation: crate::ActivationSpec,
    predicate: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    activation.resolution_payment = Some(Box::new(ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::AnteTopCardOfLibrary,
        payer: crate::TriggerPlayer::TargetPlayer { target_group: 1 },
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    }));
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: vec![one(predicate)],
            mode_choice: None,
            effects: vec![EffectSpec::BinaryBranch {
                kind: crate::BinaryBranchKind::Random,
                success: vec![EffectSpec::PlayerLosesGame {
                    recipient: EffectRecipient::Target,
                }],
                failure: vec![EffectSpec::PlayerLosesGame {
                    recipient: EffectRecipient::AbilityController,
                }],
            }],
            duration: None,
        },
        "activated.target_may_ante_top_card_or_flip",
        "ante.target_may_ante_or_flip",
    )
}

pub(super) fn ante_source_then_owned_cleanup(
    activation: crate::ActivationSpec,
    draw: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let cleanup = owned_ante_cleanup();
    let draw = EffectSpec::Primitive(crate::EffectPrimitive::Draw {
        count: NumberExpr::Constant(draw),
        recipient: EffectRecipient::AbilityController,
    });
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
                crate::SourceMovement {
                    object: vizier_content_text::effect::SourceMovementObject::Source,
                    optional: false,
                    destination: ZoneMoveDestination::SharedRegion {
                        region: vizier_rules::RegionKind::Ante,
                        placement: ZoneMovePlacement::Top,
                    },
                    followup: Some(crate::SourceMovementFollowup::Effects(vec![cleanup, draw])),
                },
            ))],
            duration: None,
        },
        "activated.move_source_then_owned_region_cleanup",
        "zone.conditional_source_move_then_effects",
    )
}

fn owned_ante_cleanup() -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
        choice: vizier_content_text::effect::ObjectSetChoice::All,
        selection: crate::MagicMovementSetSelection {
            selector: ObjectSetSelector {
                color: None,
                color_negated: false,
                region: vizier_rules::RegionKind::Ante,
                region_owner: None,
                permanent_types: Vec::new(),
                controller: None,
                owner: Some(EffectPlayer::AbilityController),
                required_subtypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                nontoken: false,
                tapped: None,
                tap_history: crate::ObjectSetTapHistory::Any,
                original_expansion: None,
                // The source is still on the battlefield while this bounded set is
                // evaluated, so it cannot be among the selected ante cards.
                exclude_source: false,
            },
            object_owner: None,
        },
        destination: ZoneMoveDestination::OwnerRegion {
            region: vizier_rules::RegionKind::Graveyard,
            placement: ZoneMovePlacement::Top,
        },
    })
}

pub(super) fn exile_ownership_payment(
    mut activation: crate::ActivationSpec,
    life: u16,
) -> (AbilityAst, &'static str, &'static str) {
    activation.resolution_objects = vec![
        ResolutionObjectSpec::Source,
        ResolutionObjectSpec::TargetGroup(1),
    ];
    activation.resolution_payment = Some(Box::new(ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::Life { amount: life },
        payer: crate::TriggerPlayer::TargetOwner { target_group: 1 },
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: vec![
            EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                ZoneMoveDestination::SharedRegion {
                    region: vizier_rules::RegionKind::Exile,
                    placement: ZoneMovePlacement::Top,
                }
                .into(),
            )),
            EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
                object: vizier_content_text::effect::SourceMovementObject::Source,
                optional: false,
                followup: None,
                destination: ZoneMoveDestination::SharedRegion {
                    region: vizier_rules::RegionKind::Exile,
                    placement: ZoneMovePlacement::Top,
                },
            })),
        ],
        alternate_effects: vec![
            EffectSpec::Primitive(crate::EffectPrimitive::ChangeResolutionObjectOwner {
                object: 0,
                owner: ResolutionObjectOwnerSpec::ResolutionObjectOwner(1),
                required_region: Some(vizier_rules::RegionKind::Exile),
            }),
            EffectSpec::Primitive(crate::EffectPrimitive::ChangeResolutionObjectOwner {
                object: 1,
                owner: ResolutionObjectOwnerSpec::AbilityController,
                required_region: Some(vizier_rules::RegionKind::Exile),
            }),
        ],
    }));
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: vec![one(TargetSpecPredicate::PermanentCharacteristics {
                required_types: Vec::new(),
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: TargetSpecControllerRelation::Any,
                owner: TargetSpecOwnerRelation::OpponentOfSourceController,
                nontoken: true,
                attacking: None,
                exclude_source: false,
                comparisons: Vec::new(),
            })],
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::MoveResolutionObject {
                    entry: None,
                    object: 0,
                    destination: ZoneMoveDestination::OwnerRegion {
                        region: vizier_rules::RegionKind::Graveyard,
                        placement: ZoneMovePlacement::Top,
                    },
                },
            )],
            duration: None,
        },
        "activated.exile_source_and_opponent_owned_target_then_life_exchange",
        "zone.resolution_payment_ownership_exchange",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    match effect {
        EffectSpec::AnteDiscardHandDrawSeven => Some(discard_ante_draw_program()),
        EffectSpec::AnteEachPlayerTopCard {
            life_total_after_ante,
        } => Some(each_player_top_card_program(*life_total_after_ante)),
        EffectSpec::AnteExchangeTargetWithLibraryTop => Some(exchange_ante_program()),
        _ => None,
    }
}

fn exchange_ante_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let ante = Register::new(2, ValueType::Region);
    let library = Register::new(3, ValueType::Region);
    let one = Register::new(4, ValueType::Int);
    let objects = Register::new(5, ValueType::ObjectSet);
    let object = Register::new(6, ValueType::Object);
    let library_target = Register::new(7, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ChangeObjectOwner),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChangeObjectOwner,
                inputs: vec![target, controller],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ResolveRegion {
                out: ante,
                kind: RegionKind::Ante,
                owner: None,
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::Select {
                out: objects,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: vec![library, one],
                maximum: 1,
            },
            Operation::Simultaneous {
                maximum: 2,
                operations: vec![
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, library, controller],
                    },
                    Operation::ForEach {
                        collection: objects,
                        item: object,
                        maximum: 1,
                        authority: IterationAuthority::FiniteCollection,
                        operations: vec![
                            Operation::AsTarget {
                                out: library_target,
                                input: object,
                            },
                            Operation::ProposeEvent {
                                kind: ProposalKind::ZoneMove,
                                inputs: vec![library_target, ante, controller],
                            },
                        ],
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

fn discard_ante_draw_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let ante = Register::new(1, ValueType::Region);
    let library = Register::new(2, ValueType::Region);
    let one = Register::new(3, ValueType::Int);
    let objects = Register::new(4, ValueType::ObjectSet);
    let object = Register::new(5, ValueType::Object);
    let target = Register::new(6, ValueType::Target);
    let seven = Register::new(7, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::DiscardHand),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::DiscardHand,
                inputs: vec![controller],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ResolveRegion {
                out: ante,
                kind: RegionKind::Ante,
                owner: None,
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::Select {
                out: objects,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: vec![library, one],
                maximum: 1,
            },
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, ante, controller],
                    },
                ],
            },
            Operation::ConstInt {
                out: seven,
                value: 7,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, seven],
            },
            Operation::Return,
        ],
    }
}

fn each_player_top_card_program(life_total_after_ante: Option<i64>) -> Program {
    life_total_after_ante.map_or_else(required_each_player_top_card_program, |life_total| {
        crate::compiler_discard::lower_each_player_resource_sequence(
            ResourceSequenceKind::OptionalTopCardAnte { life_total },
        )
    })
}

fn required_each_player_top_card_program() -> Program {
    let players = Register::new(0, ValueType::PlayerSet);
    let player = Register::new(1, ValueType::Player);
    let ante = Register::new(2, ValueType::Region);
    let one = Register::new(3, ValueType::Int);
    let library = Register::new(4, ValueType::Region);
    let objects = Register::new(5, ValueType::ObjectSet);
    let object = Register::new(6, ValueType::Object);
    let target = Register::new(7, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ResolveRegion {
                out: ante,
                kind: RegionKind::Ante,
                owner: None,
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::Simultaneous {
                maximum: MAXIMUM_BOUNDED_ITEMS,
                operations: vec![Operation::ForEach {
                    collection: players,
                    item: player,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::ResolveRegion {
                            out: library,
                            kind: RegionKind::Library,
                            owner: Some(player),
                        },
                        Operation::Select {
                            out: objects,
                            selector: SelectorKind::TopObjectsInRegion,
                            inputs: vec![library, one],
                            maximum: 1,
                        },
                        Operation::ForEach {
                            collection: objects,
                            item: object,
                            maximum: 1,
                            authority: IterationAuthority::FiniteCollection,
                            operations: vec![
                                Operation::AsTarget {
                                    out: target,
                                    input: object,
                                },
                                Operation::ProposeEvent {
                                    kind: ProposalKind::ZoneMove,
                                    inputs: vec![target, ante, player],
                                },
                            ],
                        },
                    ],
                }],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn registered_deck_restriction_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.deck-restriction.ante",
            mechanic: "deck.requires-ante",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-card-restrictions.jsonl"],
        }])
        .expect("ante restriction registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_deck_restriction_registry())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile_oracle_fixture, default_ruleset};

    #[test]
    fn target_ante_activation_retains_payment_and_costs() {
        let source = r#"{"oracle_id":"a06f8476-0a23-413a-bc28-8dc2427fdc2a","name":"Amulet of Quoz","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\n{T}, Sacrifice this artifact: Target opponent may ante the top card of their library. If they don't, you flip a coin. If you win the flip, that player loses the game. If you lose the flip, you lose the game. Activate only during your upkeep.","colors":[]}"#;
        let compiled = compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
            .expect("target ante action");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "ante.target_may_ante_or_flip")
            .expect("target ante ability");
        assert!(matches!(
            ability.spec.targets.as_slice(),
            [crate::TargetSpec {
                predicate: crate::TargetSpecPredicate::OpponentPlayer,
                ..
            }]
        ));
        // "Activate only during your upkeep" is a typed activation window, and
        // the tap and sacrifice stay the ability's costs.
        let activation = ability.spec.activation.as_ref().expect("activation");
        assert_eq!(
            activation.timing,
            crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
        );
        assert!(activation.taps_source);
        assert_eq!(
            activation.source_disposition,
            crate::ActivationSourceDisposition::Sacrifice
        );
        // The optional ante is a typed resolution stage owned by the targeted
        // player; the declined branch is the ordinary coin-flip link.
        let payment = ability
            .spec
            .resolution_payment
            .as_ref()
            .expect("ante payment stage");
        assert_eq!(
            payment.cost,
            ResolutionPaymentCostSpec::AnteTopCardOfLibrary
        );
        assert_eq!(
            payment.payer,
            crate::TriggerPlayer::TargetPlayer { target_group: 1 }
        );
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::BinaryBranch {
                kind: crate::BinaryBranchKind::Random,
                success,
                failure,
            }]
                if success.as_slice()
                    == [EffectSpec::PlayerLosesGame {
                        recipient: crate::EffectRecipient::Target,
                    }]
                    && failure.as_slice()
                        == [EffectSpec::PlayerLosesGame {
                            recipient: crate::EffectRecipient::AbilityController,
                        }]
        ));
        let linked = compiled
            .abilities
            .iter()
            .find(|candidate| {
                candidate
                    .link
                    .is_some_and(|link| link.role == vizier_content_magic::AbilityLinkRole::Pair)
                    && candidate.mechanic_id == "ante.target_may_ante_or_flip"
            })
            .expect("coin-flip branch ability");
        // The targeted player stays a typed target until its branch resolves
        // it to a player; the controller remains an independent player input.
        assert!(matches!(
            linked.program.parameters.as_slice(),
            [target, controller, ..]
                if target.value_type == vizier_rules::ValueType::Target
                    && controller.value_type == vizier_rules::ValueType::Player
        ));
        let [
            vizier_rules::Operation::If {
                then_operations,
                else_operations,
                ..
            },
            vizier_rules::Operation::Return,
        ] = linked.program.operations.as_slice()
        else {
            panic!("coin-flip branch shape");
        };
        assert!(matches!(
            then_operations.as_slice(),
            [
                vizier_rules::Operation::Query {
                    out: target_player,
                    kind: vizier_rules::QueryKind::TargetController,
                    inputs: query_inputs,
                },
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::LoseGame,
                    inputs: action_inputs,
                    ..
                }
            ] if query_inputs.as_slice() == [linked.program.parameters[0]]
                && action_inputs.as_slice() == [*target_player]
        ));
        assert!(matches!(
            else_operations.as_slice(),
            [vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::LoseGame,
                inputs,
                ..
            }] if inputs.as_slice() == [linked.program.parameters[1]]
        ));
        for candidate in [ability, linked] {
            assert!(
                candidate
                    .program
                    .operations
                    .iter()
                    .all(|operation| !matches!(
                        operation,
                        vizier_rules::Operation::NativeCall { .. }
                    ))
            );
        }
        let tempest = include_str!("../../../fixtures/cards/sets/LEG/candidates.jsonl")
            .lines()
            .find(|line| line.contains("272016e1-df1e-4376-9851-af8b1ecba2f4"))
            .expect("printed Tempest Efreet source");
        let tempest = crate::compile_oracle_fixture(tempest, &default_ruleset().expect("ruleset"))
            .expect("printed ante deck restriction");
        assert!(
            tempest
                .card
                .deck_restrictions
                .contains(&CardDeckRestriction::RequiresAnte)
        );
        let efreet = tempest
            .abilities
            .iter()
            .find(|candidate| candidate.spec.activation.is_some())
            .expect("Tempest Efreet activation");
        let payment = efreet
            .spec
            .activation
            .as_ref()
            .and_then(|activation| activation.resolution_payment.as_ref())
            .expect("target's optional life payment");
        assert_eq!(payment.cost, ResolutionPaymentCostSpec::Life { amount: 10 });
        assert_eq!(
            payment.payer,
            crate::TriggerPlayer::TargetPlayer { target_group: 1 }
        );
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
        assert_eq!(
            payment.alternate_effects,
            [EffectSpec::RandomHandProcedure {
                recipient: EffectRecipient::Target,
                kind: RandomHandProcedureKind::RevealRandomCardAndExchangeOwnership,
            }]
        );
        assert!(
            efreet
                .payment_alternate_program
                .as_ref()
                .expect("declined-payment program")
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::RandomHandProcedure))
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        crate::compile_oracle_fixture_artifact(source, &evidence)
            .expect("Amulet of Quoz artifact and rules text");
    }

    #[test]
    fn each_player_ante_compiles_to_typed_selection_and_one_zone_move_batch() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000137","name":"Any Shared Ante","layout":"normal","mana_cost":"{2}{B}","type_line":"Sorcery","oracle_text":"Each player antes the top card of their library.","colors":["B"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("shared ante");

        assert!(matches!(
            compiled.abilities[0].program.operations.as_slice(),
            [
                Operation::Select {
                    selector: SelectorKind::PlayersInTurnOrder,
                    ..
                },
                Operation::ResolveRegion {
                    kind: RegionKind::Ante,
                    owner: None,
                    ..
                },
                Operation::ConstInt { value: 1, .. },
                Operation::Simultaneous { operations, .. },
                Operation::Return,
            ] if matches!(operations.as_slice(), [Operation::ForEach { operations, .. }]
                if matches!(operations.as_slice(), [
                    Operation::ResolveRegion {
                        kind: RegionKind::Library,
                        owner: Some(_),
                        ..
                    },
                    Operation::Select {
                        selector: SelectorKind::TopObjectsInRegion,
                        maximum: 1,
                        ..
                    },
                    Operation::ForEach { operations, maximum: 1, .. },
                ] if matches!(operations.as_slice(), [
                    Operation::AsTarget { .. },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        ..
                    },
                ])))
        ));
    }

    #[test]
    fn discard_ante_draw_compiles_as_ordered_typed_effects() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000136","name":"Any Contract","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Discard your hand, ante the top card of your library, then draw seven cards.","colors":["B"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("ordered contract");

        assert!(matches!(
            compiled.abilities[0].program.operations.as_slice(),
            [
                Operation::ApplyAction {
                    kind: ActionKind::DiscardHand,
                    ..
                },
                Operation::ResolveRegion {
                    kind: RegionKind::Ante,
                    owner: None,
                    ..
                },
                Operation::ResolveRegion {
                    kind: RegionKind::Library,
                    owner: Some(_),
                    ..
                },
                Operation::ConstInt { value: 1, .. },
                Operation::Select {
                    selector: SelectorKind::TopObjectsInRegion,
                    maximum: 1,
                    ..
                },
                Operation::ForEach { operations, maximum: 1, .. },
                Operation::ConstInt { value: 7, .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                },
                Operation::Return,
            ] if matches!(operations.as_slice(), [
                Operation::AsTarget { .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                },
            ])
        ));
    }

    #[test]
    fn ante_exchange_compiles_as_ownership_change_and_one_zone_move_batch() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000138","name":"Any Ante Exchange","layout":"normal","mana_cost":"{B}{B}{B}","type_line":"Sorcery","oracle_text":"You own target card in the ante. Exchange that card with the top card of your library.","colors":["B"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("ante exchange");

        assert!(matches!(
            compiled.abilities[0].program.operations.as_slice(),
            [
                Operation::ValidateTarget { target_spec: 1, .. },
                Operation::ApplyAction {
                    kind: ActionKind::ChangeObjectOwner,
                    ..
                },
                Operation::ResolveRegion {
                    kind: RegionKind::Ante,
                    owner: None,
                    ..
                },
                Operation::ResolveRegion {
                    kind: RegionKind::Library,
                    owner: Some(_),
                    ..
                },
                Operation::ConstInt { value: 1, .. },
                Operation::Select {
                    selector: SelectorKind::TopObjectsInRegion,
                    maximum: 1,
                    ..
                },
                Operation::Simultaneous {
                    maximum: 2,
                    operations,
                },
                Operation::Return,
            ] if matches!(operations.as_slice(), [
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                },
                Operation::ForEach { operations, maximum: 1, .. },
            ] if matches!(operations.as_slice(), [
                Operation::AsTarget { .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                },
            ]))
        ));
    }

    #[test]
    fn activated_source_ante_cleanup_compiles_from_composable_parts() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Any Jeweled Relic","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\n{T}: Ante this artifact. If you do, put all other cards you own from the ante into your graveyard, then draw a card.","colors":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("conditional source ante");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| matches!(ability.ast, AbilityAst::ActivatedEffects { .. }))
            .expect("activated ability");

        assert!(matches!(
            ability.program.operations.as_slice(),
            [
                Operation::ResolveRegion {
                    kind: RegionKind::Ante,
                    owner: None,
                    ..
                },
                Operation::ProposeZoneMoveThen { operations, .. },
                Operation::Return,
            ] if operations.iter().any(|operation| matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                    ..
                }
            )) && operations.iter().any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            ))
        ));
    }

    #[test]
    fn activated_exile_life_exchange_tracks_objects_without_card_identity() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Any Bronze Relic","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\nThis artifact enters tapped.\n{4}, {T}: Exile this artifact and target nontoken permanent an opponent owns. That player may pay 10 life. If they do, put this card into its owner's graveyard. Otherwise, that player owns this card and you own the other exiled card.","colors":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("life-paid ownership exchange");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.resolution_payment.is_some())
            .expect("staged payment ability");

        assert_eq!(
            ability.spec.resolution_objects,
            [
                ResolutionObjectSpec::Source,
                ResolutionObjectSpec::TargetGroup(1),
            ]
        );
        assert!(matches!(
            ability.spec.resolution_payment.as_ref(),
            Some(ResolutionPaymentSpec {
                cost: ResolutionPaymentCostSpec::Life { amount: 10 },
                payer: crate::TriggerPlayer::TargetOwner { target_group: 1 },
                ..
            })
        ));
        assert!(
            ability
                .payment_preparation_program
                .as_ref()
                .is_some_and(|program| matches!(
                    program.operations.as_slice(),
                    [
                        Operation::ValidateTarget { target_spec: 1, .. },
                        ..,
                        Operation::Simultaneous { maximum: 2, .. },
                        Operation::Return,
                    ]
                ))
        );
        assert!(
            ability
                .payment_alternate_program
                .as_ref()
                .is_some_and(|program| {
                    program
                        .operations
                        .iter()
                        .filter(|operation| {
                            matches!(
                                operation,
                                Operation::If {
                                    then_operations,
                                    else_operations,
                                    ..
                                } if else_operations.is_empty()
                                    && matches!(then_operations.as_slice(), [
                                        Operation::ApplyAction {
                                            kind: ActionKind::ChangeObjectOwner,
                                            ..
                                        }
                                    ])
                            )
                        })
                        .count()
                        == 2
                })
        );
    }
}
