use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, RegionKind, Register, ValueType,
};

use crate::{
    AbilityAst, AbilitySpec, AbilityZone, AdditionalCostSpec, EffectPlayer, EffectSpec,
    PermanentType, ResolutionObjectChoiceSpec, TargetSpecPredicate, TriggerPlayer,
    ZoneMoveDestination, ZoneMovePlacement,
    ability_spec::{ObjectSetSelector, one, spell_effects},
};

#[path = "compiler_library_search_basic_land.rs"]
mod basic_land;
#[cfg(feature = "oracle-grammar")]
pub(crate) use basic_land::basic_land_spell;
#[path = "compiler_library_search_bounded.rs"]
mod bounded;
#[cfg(feature = "oracle-grammar")]
pub(crate) use bounded::battlefield as bounded_battlefield;
#[path = "compiler_library_search_optional_attached.rs"]
pub(crate) mod optional_attached;
#[path = "compiler_library_search_selected.rs"]
mod selected;
pub(super) use selected::choice as selected_choice;
#[path = "compiler_library_search_shuffle.rs"]
pub(crate) mod shuffle;

pub(crate) fn target_exile(
    activation: crate::ActivationSpec,
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![one(TargetSpecPredicate::Player)],
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::SearchRegion {
                    plan: crate::LibrarySearchPlan::Fixed {
                        owner: EffectPlayer::Target,
                        count,
                    },
                    destination: ZoneMoveDestination::SharedRegion {
                        region: RegionKind::Exile,
                        placement: ZoneMovePlacement::Top,
                    },
                    optional: false,
                },
            )],
            None,
        ),
        "activated.target_library_exile",
        "library.search_target_exile",
    )
}

pub(crate) fn target_hand_exchange(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![one(TargetSpecPredicate::OpponentPlayer)],
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::SearchRegion {
                    plan: crate::LibrarySearchPlan::TargetHandSizeAfterMovingHandToLibrary,
                    destination: ZoneMoveDestination::PlayerRegion {
                        region: RegionKind::Hand,
                        player: EffectPlayer::Target,
                        placement: ZoneMovePlacement::Top,
                    },
                    optional: false,
                },
            )],
            duration: None,
        },
        "activated.target_hand_to_library_then_search",
        "library.target_hand_exchange_search",
    )
}

pub(super) fn consultation(initial_exile: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::ScalarValueChoice(
                crate::ability_spec::ValueChoiceSpec {
                    domain: vizier_rules::ScalarChoiceKind::CardName,
                    chooser: crate::EffectRecipient::AbilityController,
                    use_value: crate::ability_spec::ChosenValueUse::ConsultLibrary {
                        initial_exile,
                    },
                    optional: false,
                },
            )],
            None,
        ),
        "library.consult_for_named_card",
        "card_flow.named_library_consultation",
    )
}

pub(super) fn unrestricted_to_hand() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::SearchRegion {
                    plan: crate::LibrarySearchPlan::Fixed {
                        owner: EffectPlayer::AbilityController,
                        count: 1,
                    },
                    destination: ZoneMoveDestination::PlayerRegion {
                        region: RegionKind::Hand,
                        player: EffectPlayer::AbilityController,
                        placement: ZoneMovePlacement::Top,
                    },
                    optional: false,
                },
            )],
            None,
        ),
        "library.search_controller_to_hand",
        "library.search_to_hand",
    )
}

pub(crate) fn controller_exile(count: u16) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::SearchRegion {
                    plan: crate::LibrarySearchPlan::Fixed {
                        owner: EffectPlayer::AbilityController,
                        count,
                    },
                    destination: ZoneMoveDestination::SharedRegion {
                        region: RegionKind::Exile,
                        placement: ZoneMovePlacement::Top,
                    },
                    optional: false,
                },
            )],
            None,
        ),
        "library.search_controller_exile",
        "library.search_controller_exile",
    )
}

pub(super) fn battlefield_search_ast(
    permanent_types: Vec<PermanentType>,
    required_supertypes: Vec<String>,
    required_subtypes: Vec<String>,
) -> AbilityAst {
    let choice = library_choice(permanent_types, required_supertypes, required_subtypes);
    let mut ability = spell_effects(
        Vec::new(),
        vec![
            move_library_selection(&choice, ZoneMoveDestination::SourceControllerBattlefield),
            shuffle_library(EffectPlayer::AbilityController),
        ],
        None,
    );
    if let AbilityAst::SpellEffects(spec) = &mut ability {
        spec.resolution_object_choice = Some(Box::new(choice));
    }
    ability
}

pub(super) fn library_choice(
    card_types: Vec<PermanentType>,
    required_supertypes: Vec<String>,
    required_subtypes: Vec<String>,
) -> ResolutionObjectChoiceSpec {
    ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::ZoneCards {
            zone: AbilityZone::Library,
            card_types,
            required_supertypes,
            required_subtypes,
        },
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: true,
    }
}

pub(super) fn move_library_selection(
    choice: &ResolutionObjectChoiceSpec,
    destination: ZoneMoveDestination,
) -> EffectSpec {
    let TargetSpecPredicate::ZoneCards {
        card_types,
        required_subtypes,
        ..
    } = &choice.predicate
    else {
        unreachable!("library choice constructs a zone-card predicate")
    };
    EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
        choice: vizier_content_text::effect::ObjectSetChoice::All,
        selection: crate::MagicMovementSetSelection {
            selector: ObjectSetSelector {
                color: None,
                color_negated: false,
                region: RegionKind::Library,
                region_owner: Some(EffectPlayer::AbilityController),
                permanent_types: card_types.clone(),
                controller: None,
                owner: None,
                required_subtypes: required_subtypes.clone(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                nontoken: false,
                tapped: None,
                tap_history: crate::ObjectSetTapHistory::Any,
                original_expansion: None,
                exclude_source: false,
            },
            object_owner: None,
        },
        destination,
    })
}

pub(super) fn shuffle_library(player: EffectPlayer) -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::ShuffleRegion {
        region: crate::MagicLibraryRegion { player },
    })
}

pub(super) fn qualified_to_hand(
    predicate: TargetSpecPredicate,
    with_additional_sacrifice: bool,
) -> AbilityAst {
    let mut ast = spell_effects(
        Vec::new(),
        vec![EffectSpec::Primitive(
            crate::EffectPrimitive::SearchRegion {
                plan: crate::LibrarySearchPlan::Fixed {
                    owner: EffectPlayer::AbilityController,
                    count: 1,
                },
                destination: ZoneMoveDestination::PlayerRegion {
                    region: RegionKind::Hand,
                    player: EffectPlayer::AbilityController,
                    placement: ZoneMovePlacement::Top,
                },
                optional: false,
            },
        )],
        None,
    );
    let AbilityAst::SpellEffects(spec) = &mut ast else {
        unreachable!("spell_effects constructs spell AST")
    };
    if with_additional_sacrifice {
        spec.additional_costs.push(AdditionalCostSpec::Sacrifice(
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        ));
    }
    spec.resolution_object_choice = Some(Box::new(ResolutionObjectChoiceSpec {
        predicate,
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: true,
    }));
    ast
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if let Some(program) = selected::lower(effect) {
        return Some(program);
    }
    if let Some(program) = basic_land::lower(effect) {
        return Some(program);
    }
    if matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
            plan: crate::LibrarySearchPlan::TargetHandSizeAfterMovingHandToLibrary,
            destination: ZoneMoveDestination::PlayerRegion {
                region: RegionKind::Hand,
                player: EffectPlayer::Target,
                placement: ZoneMovePlacement::Top,
            },
            optional: false,
        })
    ) {
        return Some(target_hand_exchange_program());
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
        plan:
            crate::LibrarySearchPlan::Fixed {
                owner: EffectPlayer::Target,
                count,
            },
        destination:
            ZoneMoveDestination::SharedRegion {
                region: RegionKind::Exile,
                placement: ZoneMovePlacement::Top,
            },
        optional: false,
    }) = effect
    {
        return Some(lower_target_library_exile(*count));
    }
    let EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
        plan:
            crate::LibrarySearchPlan::Fixed {
                owner: EffectPlayer::AbilityController,
                count: requested_count,
            },
        destination,
        optional,
    }) = effect
    else {
        return None;
    };
    let (destination_region, destination_owner) = match destination {
        ZoneMoveDestination::PlayerRegion {
            region: RegionKind::Hand,
            player: EffectPlayer::AbilityController,
            placement: ZoneMovePlacement::Top,
        } if (1..=MAXIMUM_BOUNDED_ITEMS).contains(requested_count) => (RegionKind::Hand, true),
        ZoneMoveDestination::SharedRegion {
            region: RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        } if !*optional => (RegionKind::Exile, false),
        _ => return None,
    };
    Some({
        let player = Register::new(0, ValueType::Player);
        let library = Register::new(1, ValueType::Region);
        let hand = Register::new(2, ValueType::Region);
        let count = Register::new(3, ValueType::Int);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
                Capability::CoreAction(ActionKind::SearchRegion),
                Capability::CoreAction(ActionKind::ShuffleLibrary),
            ]),
            operations: vec![
                Operation::ResolveRegion {
                    out: library,
                    kind: RegionKind::Library,
                    owner: Some(player),
                },
                Operation::ResolveRegion {
                    out: hand,
                    kind: destination_region,
                    owner: destination_owner.then_some(player),
                },
                Operation::ConstInt {
                    out: count,
                    value: i64::from(*requested_count),
                },
                Operation::ApplyAction {
                    kind: ActionKind::SearchRegion,
                    inputs: vec![player, player, library, hand, count],
                    continuation_slot: Some(0),
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::ApplyAction {
                    kind: ActionKind::ShuffleLibrary,
                    inputs: vec![player],
                    continuation_slot: None,
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        }
    })
}

fn target_hand_exchange_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let target_player = Register::new(2, ValueType::Player);
    let hand = Register::new(3, ValueType::Region);
    let library = Register::new(4, ValueType::Region);
    let all_cards_count = Register::new(5, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SearchRegion),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: target_player,
                kind: vizier_rules::QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(target_player),
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(target_player),
            },
            Operation::ConstInt {
                out: all_cards_count,
                value: i64::from(MAXIMUM_BOUNDED_ITEMS),
            },
            Operation::ApplyAction {
                kind: ActionKind::SearchRegion,
                inputs: vec![target_player, controller, hand, library, all_cards_count],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

fn lower_target_library_exile(count: u16) -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let target_player = Register::new(2, ValueType::Player);
    let library = Register::new(3, ValueType::Region);
    let exile = Register::new(4, ValueType::Region);
    let count_register = Register::new(5, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SearchRegion),
            Capability::CoreAction(ActionKind::ShuffleLibrary),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: target_player,
                kind: vizier_rules::QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(target_player),
            },
            Operation::ResolveRegion {
                out: exile,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::ConstInt {
                out: count_register,
                value: i64::from(count),
            },
            Operation::ApplyAction {
                kind: ActionKind::SearchRegion,
                inputs: vec![target_player, controller, library, exile, count_register],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs: vec![target_player],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_unstaged_selected_library_search(spec: &AbilitySpec) -> Option<Program> {
    if !matches!(
        spec.kind,
        crate::AbilityKind::Spell | crate::AbilityKind::Triggered
    ) || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
    {
        return None;
    }
    let choice = spec.resolution_object_choice.as_ref()?;
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
            choice: vizier_content_text::effect::ObjectSetChoice::All,
            selection:
                crate::MagicMovementSetSelection {
                    selector,
                    object_owner: None,
                },
            destination,
        }),
        EffectSpec::Primitive(crate::EffectPrimitive::ShuffleRegion {
            region:
                crate::MagicLibraryRegion {
                    player: EffectPlayer::AbilityController,
                },
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let (destination_region, destination_owner) = match *destination {
        ZoneMoveDestination::SourceControllerBattlefield => (RegionKind::Battlefield, None),
        ZoneMoveDestination::PlayerRegion {
            region: RegionKind::Hand,
            player: EffectPlayer::AbilityController,
            placement: ZoneMovePlacement::Top,
        } => (RegionKind::Hand, Some(controller_register())),
        _ => return None,
    };
    let TargetSpecPredicate::ZoneCards {
        zone,
        card_types,
        required_supertypes,
        required_subtypes,
    } = &choice.predicate
    else {
        return None;
    };
    let spell_choice = spec.kind == crate::AbilityKind::Spell;
    let expected_choice_players = (
        TriggerPlayer::AbilityController,
        TriggerPlayer::AbilityController,
    );
    if selector.region != RegionKind::Library
        || selector.region_owner != Some(EffectPlayer::AbilityController)
        || selector.controller.is_some()
        || selector.owner.is_some()
        || selector.color.is_some()
        || selector.color_negated
        || !selector.excluded_subtypes.is_empty()
        || !selector.excluded_keywords.is_empty()
        || selector.original_expansion.is_some()
        || selector.nontoken
        || selector.tapped.is_some()
        || selector.tap_history != crate::ObjectSetTapHistory::Any
        || selector.exclude_source
        || (choice.source_player, choice.chooser) != expected_choice_players
        || choice.minimum > choice.maximum
        || choice.maximum == 0
        || choice.maximum > MAXIMUM_BOUNDED_ITEMS
        || (spell_choice && (choice.minimum > 1 || choice.maximum != 1))
        || *zone != AbilityZone::Library
        || *card_types != selector.permanent_types
        || *required_subtypes != selector.required_subtypes
        || (!spell_choice && required_supertypes != &["Basic".to_owned()])
    {
        return None;
    }
    if spell_choice && destination_region != RegionKind::Battlefield {
        return None;
    }
    if !spell_choice && destination_owner.is_none() {
        return None;
    }
    let controller = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let destination = Register::new(2, ValueType::Region);
    let count = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if spell_choice {
            ProgramKind::Resolution
        } else {
            ProgramKind::TriggerResolution
        },
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::SearchRegion),
            Capability::CoreAction(ActionKind::ShuffleLibrary),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ResolveRegion {
                out: destination,
                kind: destination_region,
                owner: destination_owner,
            },
            Operation::ConstInt {
                out: count,
                value: i64::from(choice.maximum),
            },
            Operation::ApplyAction {
                kind: ActionKind::SearchRegion,
                inputs: vec![controller, controller, library, destination, count],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            shuffle::operation(controller, None, MAXIMUM_BOUNDED_ITEMS),
            Operation::Return,
        ],
    })
}

fn controller_register() -> Register {
    Register::new(0, ValueType::Player)
}

#[cfg(test)]
mod tests {
    use vizier_rules::{ActionKind, Operation};

    use crate::{
        AbilityAst, AdditionalCostSpec, EffectSpec, PermanentType, TargetSpecPredicate,
        ZoneMoveDestination, compile_oracle_fixture, default_ruleset,
    };

    #[test]
    fn unrestricted_library_search_compiles_without_card_identity() {
        super::bounded::tests::bounded_recruitment_compiles_renders_and_roundtrips();
        super::bounded::tests::bounded_recruitment_does_not_erase_distinct_clauses();
        super::bounded::tests::bounded_search_compiles_shared_moves_and_roundtrips_without_source();
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Any Tutor","layout":"normal","mana_cost":"{1}{B}","type_line":"Sorcery","oracle_text":"Search your library for a card, put that card into your hand, then shuffle.","colors":["B"]}"#;
        let compiled = compile_oracle_fixture(source, &ruleset).expect("library search");

        assert!(matches!(
            compiled.abilities[0].ast,
            AbilityAst::SpellEffects(ref spec)
                if matches!(
                    spec.effects.as_slice(),
                    [EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
                        plan: crate::LibrarySearchPlan::Fixed {
                            owner: crate::EffectPlayer::AbilityController,
                            count: 1,
                        },
                        ..
                    })]
                )
        ));
        assert_eq!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .filter_map(|operation| match operation {
                    Operation::ApplyAction { kind, .. } => Some(*kind),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            vec![ActionKind::SearchRegion, ActionKind::ShuffleLibrary]
        );
        assert!(
            !compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
        target_library_search_compiles_to_typed_count_action();
        targeted_hand_exchange_compiles_without_card_identity();
        filtered_battlefield_search_reads_any_subtype_and_round_trips();
        basic_land_battlefield_search_round_trips();
        creature_search_uses_generic_search_with_typed_choice();
    }

    fn target_library_search_compiles_to_typed_count_action() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Any Search Relic","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}, {T}, Sacrifice this artifact: Search target player's library for three cards and exile them. Then that player shuffles.","colors":[]}"#;
        let compiled = compile_oracle_fixture(source, &ruleset).expect("target library search");
        let program = &compiled.abilities[0].program;

        assert!(
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(
                    ActionKind::SearchRegion,
                ))
        );
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::SearchRegion,
                continuation_slot: Some(0),
                ..
            }
        )));
        assert!(
            program
                .operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        );
    }

    const HAND_EXCHANGE_EFFECT: &str = "Target opponent puts the cards from their hand on top of their library. Search that player's library for that many cards. That player puts those cards into their hand, then shuffles.";

    fn hand_exchange_source(oracle_id: &str, cost: &str) -> String {
        format!(
            r#"{{"oracle_id":"{oracle_id}","name":"Any Hand Exchange Mask","layout":"normal","mana_cost":"{{5}}","type_line":"Artifact","oracle_text":"This artifact enters tapped.\n{cost}: {HAND_EXCHANGE_EFFECT}","keywords":[]}}"#
        )
    }

    fn activated(compiled: &crate::CompiledCard) -> &crate::CompiledAbility {
        compiled
            .abilities
            .iter()
            .find(|ability| matches!(ability.ast, AbilityAst::ActivatedEffects { .. }))
            .expect("activated ability")
    }

    fn targeted_hand_exchange_compiles_without_card_identity() {
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = compile_oracle_fixture(
            &hand_exchange_source(
                "00000000-0000-4000-8000-000000000334",
                "{1}, {T}, Sacrifice this artifact",
            ),
            &ruleset,
        )
        .expect("targeted hand exchange");
        let ability = activated(&compiled);
        let AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets,
            effects,
            ..
        } = &ability.ast
        else {
            panic!("activated effects")
        };
        assert!(
            activation.taps_source
                && activation.source_disposition == crate::ActivationSourceDisposition::Sacrifice
                && additional_costs.is_empty()
        );
        assert!(matches!(
            targets.as_slice(),
            [crate::TargetSpec {
                predicate: TargetSpecPredicate::OpponentPlayer,
                ..
            }]
        ));
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::SearchRegion {
                    plan: crate::LibrarySearchPlan::TargetHandSizeAfterMovingHandToLibrary,
                    ..
                }
            )]
        ));
        assert!(ability.program.required_capabilities.contains(
            &vizier_rules::Capability::CoreAction(ActionKind::SearchRegion)
        ));

        let compiled = compile_oracle_fixture(
            &hand_exchange_source(
                "00000000-0000-4000-8000-000000000335",
                "{1}, Sacrifice a land",
            ),
            &ruleset,
        )
        .expect("targeted hand exchange behind an additional cost");
        let AbilityAst::ActivatedEffects {
            additional_costs, ..
        } = &activated(&compiled).ast
        else {
            panic!("activated effects")
        };
        assert_eq!(
            additional_costs.as_slice(),
            [crate::AdditionalCostSpec::Sacrifice(
                TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Land])
            )]
        );
    }

    fn battlefield_search_card(
        oracle_id: &str,
        name: &str,
        article: &str,
        subtype: &str,
    ) -> String {
        format!(
            r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Sorcery","oracle_text":"Search your library for {article} {subtype} card, put that card onto the battlefield, then shuffle.","colors":["G"]}}"#
        )
    }

    /// One subtype-generic owner reads every "Search your library for a
    /// `Subtype` card, put that card onto the battlefield, then shuffle."
    /// clause and renders the exact Oracle sentence back.
    fn filtered_battlefield_search_reads_any_subtype_and_round_trips() {
        let ruleset = default_ruleset().expect("ruleset");
        for (oracle_id, name, article, subtype) in [
            (
                "00000000-0000-4000-8000-000000000182",
                "Nature's Lore",
                "a",
                "Forest",
            ),
            (
                "00000000-0000-4000-8000-000000000183",
                "Island Lore",
                "an",
                "Island",
            ),
        ] {
            let source = battlefield_search_card(oracle_id, name, article, subtype);
            let compiled =
                compile_oracle_fixture(&source, &ruleset).expect("filtered library search");
            assert!(matches!(
                compiled.abilities[0].ast,
                AbilityAst::SpellEffects(ref spec)
                    if matches!(
                        spec.effects.as_slice(),
                        [EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
                choice: vizier_content_text::effect::ObjectSetChoice::All, selection: crate::MagicMovementSetSelection { selector, .. }, destination: ZoneMoveDestination::SourceControllerBattlefield }), EffectSpec::Primitive(crate::EffectPrimitive::ShuffleRegion { region: crate::MagicLibraryRegion { .. } })]
                        if selector.permanent_types.is_empty()
                            && selector.required_subtypes == [subtype.to_owned()]
                    )
            ));
            assert_eq!(
                compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .filter_map(|operation| match operation {
                        Operation::ApplyAction { kind, .. } => Some(*kind),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
                vec![ActionKind::SearchRegion, ActionKind::ShuffleLibrary]
            );
            let choice = compiled.abilities[0]
                .spec
                .resolution_object_choice
                .as_ref()
                .expect("searched card choice");
            assert_eq!(
                choice.predicate,
                crate::TargetSpecPredicate::ZoneCards {
                    zone: crate::AbilityZone::Library,
                    card_types: Vec::new(),
                    required_supertypes: Vec::new(),
                    required_subtypes: vec![subtype.to_owned()],
                }
            );

            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("loaded pack");
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id)
                    .plain_text(&loaded.catalog)
                    .expect("rendered text");
            assert_eq!(
                rendered,
                format!(
                    "Search your library for {article} {subtype} card, put that card onto the battlefield, then shuffle."
                )
            );
        }
    }

    fn basic_land_battlefield_search_round_trips() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000185","name":"Any Wilds","layout":"normal","mana_cost":"{2}{G}","type_line":"Sorcery","oracle_text":"Search your library for a basic land card, put that card onto the battlefield, then shuffle.","colors":["G"]}"#;
        let compiled = compile_oracle_fixture(source, &ruleset).expect("basic-land library search");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("loaded pack");
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect("rendered text");
        assert_eq!(
            rendered,
            "Search your library for a basic land card, put that card onto the battlefield, then shuffle."
        );
    }

    fn creature_search_uses_generic_search_with_typed_choice() {
        let ruleset = default_ruleset().expect("ruleset");
        let creature_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Altar of Bone","layout":"normal","mana_cost":"{G}","type_line":"Sorcery","oracle_text":"Search your library for a creature card, reveal it, put it into your hand, then shuffle.","colors":["G"]}"#;
        let creature_compiled =
            compile_oracle_fixture(creature_source, &ruleset).expect("library search");

        assert!(matches!(
            creature_compiled.abilities[0].ast,
            AbilityAst::SpellEffects(ref spec)
                if matches!(
                    spec.effects.as_slice(),
                    [EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion { .. })]
                )
        ));
        assert!(
            creature_compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| {
                    matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::SearchRegion,
                            ..
                        }
                    )
                })
        );
        let choice = creature_compiled.abilities[0]
            .spec
            .resolution_object_choice
            .as_ref()
            .expect("typed creature choice");
        assert_eq!(choice.minimum, 0);
        assert_eq!(choice.maximum, 1);
        assert!(choice.reveal);
        assert_eq!(
            choice.predicate,
            TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library,
                card_types: vec![PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
            }
        );

        let altar_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000183","name":"Altar of Bone","layout":"normal","mana_cost":"{G}{W}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nSearch your library for a creature card, reveal it, put it into your hand, then shuffle.","colors":["G","W"]}"#;
        let altar_compiled =
            compile_oracle_fixture(altar_source, &ruleset).expect("library search");
        assert!(matches!(
            altar_compiled.abilities[0].ast,
            AbilityAst::SpellEffects(ref spec)
                if matches!(
                    spec.additional_costs.as_slice(),
                    [AdditionalCostSpec::Sacrifice(
                        TargetSpecPredicate::PermanentTypes(types)
                    )] if types == &[PermanentType::Creature]
                ) && matches!(
                    spec.effects.as_slice(),
                    [EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion { .. })]
                )
        ));
    }
}
