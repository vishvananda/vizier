#[path = "catalog_integrated_tag_tests.rs"]
mod integrated_tag_tests;
use super::*;

#[path = "catalog_adapt_tests.rs"]
mod adapt_tests;
#[path = "catalog_characteristic_expression_tests.rs"]
mod characteristic_expression_tests;
#[path = "catalog_controller_effect_tests.rs"]
mod controller_effect_tests;
#[path = "catalog_countered_number_tests.rs"]
mod countered_number_tests;
#[path = "catalog_duration_tests.rs"]
mod duration_tests;
#[path = "catalog_ordered_resolution_action_tests.rs"]
mod ordered_resolution_action_tests;
#[path = "catalog_rule_operand_tests.rs"]
mod rule_operand_tests;
#[path = "catalog_scalar_tag_tests.rs"]
mod scalar_tag_tests;
#[path = "catalog_schedule_boundary_tests.rs"]
mod schedule_boundary_tests;
#[path = "catalog_speed_number_tests.rs"]
mod speed_number_tests;
#[path = "catalog_turn_damage_tests.rs"]
mod turn_damage_tests;
#[path = "catalog_vivid_number_tests.rs"]
mod vivid_number_tests;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, ContributionKind, DurationCharacteristic, DurationComparison,
    DurationCondition, DurationKind, DurationObject, DurationPlayer, DurationStep, IR_VERSION,
    IntegerComparison, IntegerDivisionRounding, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    ProgramKind, ProposalKind, RegionKind, RestrictionKind, ScheduleBoundaryKind, SelectorKind,
    ValueType,
};

#[test]
fn typed_action_program_round_trips_with_its_capability() {
    crate::read_ahead::tests::chapter_declaration_is_bounded_and_distinct_from_other_entry_choices(
    );
    super::values::domain_number_tests::domain_numeric_tag_roundtrips_and_is_not_an_announcement_cost();
    crate::graveyard_count_program::tests::count_program_decoding_checks_region_owner_filter_and_consumer();
    super::values::graveyard_number_tests::graveyard_count_tag_roundtrips_and_refuses_unknown_type_masks();
    super::permanent_condition::turn_type::tests::conditional_type_admission_requires_a_nonrecursive_guard();
    super::harmonize::tests::harmonize_codec_preserves_legacy_bytes_and_refuses_invalid_costs();
    super::miracle::tests::miracle_codec_preserves_legacy_bytes_and_refuses_invalid_costs();
    crate::vivid::tests::vivid_mana_and_draw_programs_verify();
    vivid_number_tests::vivid_number_preserves_its_tag_and_refuses_unbound_costs_and_unknown_tags();
    crate::counter_move::tests::exact_decoder_refuses_changed_transfer_operands();
    crate::model::loyalty::tests::loyalty_payment_preserves_sign_zero_and_chosen_x();
    super::loyalty::tests::loyalty_tags_round_trip_and_unknown_tags_are_refused();

    crate::blight::tests::blight_decoder_requires_the_complete_canonical_instruction();
    crate::model::stable_gift_tags_roundtrip_and_refuse_unknown_values();
    crate::rules_text::gift_text_retains_the_parameter_and_delivery_boundary();
    super::gift_tests::gift_catalog_roundtrip_preserves_other_costs_and_commits_the_kind();
    super::gift_tests::gift_catalog_refuses_unknown_tags_and_noncanonical_sections();
    crate::static_program::assert_characteristic_decoding();
    crate::static_program::selected::characteristics::tests::selected_card_type_change_decodes_replacement_and_subtype();
    crate::static_program::selected::characteristics::tests::selected_name_decoder_requires_all_four_ordered_hash_words();
    crate::static_program::adamant::tests::entry_guard_refuses_wrong_color_threshold_and_counter_wiring();
    crate::static_program::converge::tests::entry_decoder_requires_the_count_query_to_feed_the_counter_amount();
    crate::sunburst::tests::decoder_requires_both_counter_kinds_and_actual_payment_query();
    super::splice_tests::splice_catalog_round_trips_alongside_other_casting_costs();
    super::splice_tests::splice_decoder_rejects_unknown_tags_and_invalid_references();
    super::values::source_union_tag_round_trips_and_preserves_previous_tags();
    super::mutate_tests::mutate_catalog_round_trips_cost_permission_and_other_casting_fields();
    super::mutate_tests::mutate_decoder_rejects_unknown_feature_bits_and_invalid_costs();
    crate::validate::activated_mana_cost_tests::
        non_tapping_any_color_mana_activation_cost_shape_is_valid();

    let target = Register::new(0, ValueType::Target);
    let tapped = Register::new(1, ValueType::Bool);
    let player = Register::new(2, ValueType::Player);
    let source_region = Register::new(3, ValueType::Region);
    let destination_region = Register::new(4, ValueType::Region);
    let count = Register::new(5, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player, source_region, destination_region],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::GrantExtraTurn),
            Capability::CoreAction(ActionKind::SearchRegion),
            Capability::CoreAction(ActionKind::ShuffleLibrary),
            Capability::CoreAction(ActionKind::SacrificeObject),
            Capability::CoreAction(ActionKind::ReorderRegionTop),
            Capability::CoreAction(ActionKind::MayShuffleLibrary),
        ]),
        operations: vec![
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::GrantExtraTurn,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::SearchRegion,
                inputs: vec![player, player, source_region, destination_region, count],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstInt {
                out: count,
                value: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![player, source_region, count],
                continuation_slot: Some(1),
                item_bound: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::MayShuffleLibrary,
                inputs: vec![player, player],
                continuation_slot: Some(2),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");

    crate::static_program::death_history::tests::conditional_entry_decoder_requires_exact_history_and_counter_operands();
    let incoming = Register::new(0, ValueType::Target);
    let counter = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let replacement = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::PutEntryCounters,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: counter,
                value: 1,
            },
            Operation::ConstInt {
                out: count,
                value: 7,
            },
            Operation::ApplyAction {
                kind: ActionKind::PutEntryCounters,
                inputs: vec![incoming, counter, count],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &replacement).expect("encoded entry-counter program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("entry-counter program decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded entry-counter program"),
        replacement
    );
    decoder.finish().expect("complete entry-counter program");
}

#[test]
fn typed_object_selectors_and_bulk_destruction_round_trip() {
    let region = Register::new(0, ValueType::Region);
    let mask = Register::new(1, ValueType::Int);
    let card_types = Register::new(2, ValueType::ObjectSet);
    let land_types = Register::new(3, ValueType::ObjectSet);
    let regeneration_allowed = Register::new(4, ValueType::Bool);
    let player = Register::new(5, ValueType::Player);
    let owned = Register::new(6, ValueType::ObjectSet);
    let target = Register::new(7, ValueType::Target);
    let target_mana_value = Register::new(8, ValueType::Int);
    let blocking = Register::new(9, ValueType::ObjectSet);
    let target_is_snow = Register::new(10, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![region, player, target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: mask,
                value: 1,
            },
            Operation::Select {
                out: card_types,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![region, mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: land_types,
                selector: SelectorKind::ObjectsInRegionByBasicLandType,
                inputs: vec![region, mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: owned,
                selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                inputs: vec![card_types, player],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: blocking,
                selector: SelectorKind::ObjectsInSetBlocking,
                inputs: vec![card_types],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: target_mana_value,
                kind: vizier_rules::QueryKind::TargetManaValue,
                inputs: vec![target],
            },
            Operation::Query {
                out: target_is_snow,
                kind: vizier_rules::QueryKind::TargetIsSnow,
                inputs: vec![target],
            },
            Operation::ConstBool {
                out: regeneration_allowed,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![owned, regeneration_allowed],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded typed object selection");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("typed object selection decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded typed object selection"),
        program
    );
    decoder.finish().expect("complete typed object selection");
}

#[test]
fn prevention_shield_address_program_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let target = Register::new(1, ValueType::Target);
    let amount = Register::new(2, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreatePreventionShield,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: player,
            },
            Operation::ConstInt {
                out: amount,
                value: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs: vec![target, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded prevention shield program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("prevention shield program decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded prevention shield program"),
        program
    );
    decoder
        .finish()
        .expect("complete prevention shield program");
}

#[test]
fn prevention_effect_action_program_round_trips() {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let cost = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player, cost, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::CreatePreventionShield),
            Capability::CoreAction(ActionKind::CreateCombatDamagePrevention),
            Capability::CoreAction(ActionKind::CreateDamageRedirectionToPlayer),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs: vec![target, amount, cost, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateCombatDamagePrevention,
                inputs: Vec::new(),
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDamageRedirectionToPlayer,
                inputs: vec![target, player, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded prevention-effect program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("prevention-effect program decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded prevention-effect program"),
        program
    );
    decoder
        .finish()
        .expect("complete prevention-effect program");
}

#[test]
fn chosen_source_prevention_action_program_round_trips() {
    let target = Register::new(0, ValueType::Target);
    let filter_kind = Register::new(1, ValueType::Int);
    let filter_mask = Register::new(2, ValueType::Int);
    let gain_life = Register::new(3, ValueType::Bool);
    let unprevented = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, filter_kind, filter_mask, gain_life, unprevented],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CreateChosenSourceDamagePrevention),
            Capability::CoreAction(ActionKind::CreateChosenSourceDamageRedirection),
            Capability::CoreAction(ActionKind::CreateUnblockedCombatDamagePrevention),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamagePrevention,
                inputs: vec![filter_kind, filter_mask, gain_life],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamageRedirection,
                inputs: vec![target],
                continuation_slot: Some(1),
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateUnblockedCombatDamagePrevention,
                inputs: vec![unprevented],
                continuation_slot: Some(2),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded chosen-source prevention program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("chosen-source prevention program decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded chosen-source prevention program"),
        program
    );
    decoder
        .finish()
        .expect("complete chosen-source prevention program");
}

#[test]
fn public_object_decision_action_program_round_trips() {
    let target = Register::new(0, ValueType::Target);
    let domain = Register::new(1, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, domain],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseTextWordSubstitution),
            Capability::CoreAction(ActionKind::ChooseTappedState),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ChooseTextWordSubstitution,
                inputs: vec![target, domain],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseTappedState,
                inputs: vec![target],
                continuation_slot: Some(1),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded public object decision program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("public object decision program decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded public object decision program"),
        program
    );
    decoder
        .finish()
        .expect("complete public object decision program");
}

#[test]
fn entry_decision_action_program_round_trips() {
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseEntryValue),
        ]),
        operations: vec![
            Operation::ConstEntryValueDomain {
                out: Register::new(0, ValueType::EntryValueDomain),
                value: vizier_rules::EntryValueKind::CreatureType,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryValue,
                inputs: vec![Register::new(0, ValueType::EntryValueDomain)],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::ConstEntryValueDomain {
                out: Register::new(1, ValueType::EntryValueDomain),
                value: vizier_rules::EntryValueKind::Opponent,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryValue,
                inputs: vec![Register::new(1, ValueType::EntryValueDomain)],
                continuation_slot: Some(1),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded entry decision program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("entry decision program decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded entry decision program"),
        program
    );
    decoder.finish().expect("complete entry decision program");

    let mut encoder = Encoder::default();
    encode_operation(&mut encoder, &program.operations[0], 0).expect("domain constant");
    let domain_bytes = encoder.finish();
    // The tags of the list, the first and last anchor word pairs, the first
    // and last name restrictions, the list after them, the new controller, the
    // parity, and the other creature.
    for tag in (5..=16).chain([240, 241, 248, 249, 252, 253, 254]) {
        let mut bytes = domain_bytes.clone();
        *bytes.last_mut().expect("domain tag") = tag;
        assert_eq!(
            decode_operation(&mut Decoder::new(&bytes).unwrap(), 0).unwrap(),
            Operation::ConstEntryValueDomain {
                out: Register::new(0, ValueType::EntryValueDomain),
                value: vizier_rules::EntryValueKind::from_tag(tag).unwrap(),
            }
        );
    }
    // The tag before the first value and tags that no value has.
    for tag in [0, 250, 251, 255] {
        let mut invalid = domain_bytes.clone();
        *invalid.last_mut().expect("domain tag") = tag;
        assert!(decode_operation(&mut Decoder::new(&invalid).unwrap(), 0).is_err());
    }
}

#[test]
fn copy_decision_action_programs_round_trip() {
    let entry_inputs = [
        Register::new(0, ValueType::ObjectSet),
        Register::new(1, ValueType::Bool),
        Register::new(2, ValueType::Bool),
    ];
    let target = Register::new(0, ValueType::Target);
    let copy_colors = Register::new(1, ValueType::Bool);
    let retain_ability = Register::new(2, ValueType::Bool);
    let replace_colors = Register::new(1, ValueType::Bool);
    let replacement_color = Register::new(2, ValueType::Int);
    let may_choose_new_targets = Register::new(3, ValueType::Bool);
    let programs = [
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![
                target,
                replace_colors,
                replacement_color,
                may_choose_new_targets,
            ],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::CopyTargetSpell),
            ]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::CopyTargetSpell,
                    inputs: vec![
                        target,
                        replace_colors,
                        replacement_color,
                        may_choose_new_targets,
                    ],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
        },
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Replacement,
            parameters: entry_inputs.to_vec(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::ChooseEntryCopy),
            ]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::ChooseEntryCopy,
                    inputs: entry_inputs.to_vec(),
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
        },
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![target, copy_colors, retain_ability],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::MayBecomeCopyOfTarget),
            ]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::MayBecomeCopyOfTarget,
                    inputs: vec![target, copy_colors, retain_ability],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
        },
    ];

    for program in programs {
        let mut encoder = Encoder::default();
        encode_program(&mut encoder, &program).expect("encoded copy decision program");
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).expect("copy decision program decoder");
        assert_eq!(
            decode_program(&mut decoder).expect("decoded copy decision program"),
            program
        );
        decoder.finish().expect("complete copy decision program");
    }
}

#[test]
fn counter_payment_action_program_round_trips() {
    adapt_tests::assertions();
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let tap_mana_lands_if_unpaid = Register::new(2, ValueType::Bool);
    let empty_mana_pool_if_unpaid = Register::new(3, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![
            target,
            amount,
            tap_mana_lands_if_unpaid,
            empty_mana_pool_if_unpaid,
        ],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CounterTargetUnlessControllerPays),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                inputs: vec![
                    target,
                    amount,
                    tap_mana_lands_if_unpaid,
                    empty_mana_pool_if_unpaid,
                ],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded counter-payment program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("counter-payment program decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded counter-payment program"),
        program
    );
    decoder.finish().expect("complete counter-payment program");
}

#[test]
fn target_player_mana_action_program_round_trips() {
    let target = Register::new(0, ValueType::Target);
    let mana_ability_only = Register::new(1, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, mana_ability_only],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::TapLandsControlledByTargetPlayer),
            Capability::CoreAction(ActionKind::EmptyTargetPlayerManaPool),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::TapLandsControlledByTargetPlayer,
                inputs: vec![target, mana_ability_only],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: ActionKind::EmptyTargetPlayerManaPool,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded target-player mana program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("target-player mana program decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded target-player mana program"),
        program
    );
    decoder
        .finish()
        .expect("complete target-player mana program");
}

#[test]
fn combat_assignment_action_programs_round_trip() {
    for (kind, continuation_slot, item_bound, required_capabilities) in [
        (
            ActionKind::ReassignCombatBlocks,
            Some(0),
            MAXIMUM_BOUNDED_ITEMS,
            BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::ReassignCombatBlocks),
            ]),
        ),
        (
            ActionKind::ForceTargetBlocksAllAttackers,
            None,
            2,
            BTreeSet::from([Capability::CoreAction(
                ActionKind::ForceTargetBlocksAllAttackers,
            )]),
        ),
    ] {
        let inputs = kind
            .contract()
            .inputs
            .iter()
            .enumerate()
            .map(|(index, value_type)| Register::new(u16::try_from(index).unwrap(), *value_type))
            .collect::<Vec<_>>();
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: inputs.clone(),
            captures: Vec::new(),
            required_capabilities,
            operations: vec![
                Operation::ApplyAction {
                    kind,
                    inputs,
                    continuation_slot,
                    item_bound,
                },
                Operation::Return,
            ],
        };
        let mut encoder = Encoder::default();
        encode_program(&mut encoder, &program).expect("encoded combat-assignment program");
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).expect("combat-assignment program decoder");
        assert_eq!(
            decode_program(&mut decoder).expect("decoded combat-assignment program"),
            program
        );
        decoder
            .finish()
            .expect("complete combat-assignment program");
    }
}

#[test]
fn keyword_filtered_object_damage_program_round_trips() {
    crate::model::keyword_phasing_tests::phasing_tag_is_stable_and_distinct();
    crate::model::keyword_double_strike_tests::double_strike_has_a_stable_distinct_typed_keyword_tag();
    crate::model::keyword_hexproof_tests::hexproof_has_a_stable_distinct_keyword_tag();
    crate::model::keyword_shadow_tests::shadow_has_a_distinct_stable_keyword_tag();
    let region = Register::new(0, ValueType::Region);
    let objects = Register::new(1, ValueType::ObjectSet);
    let keyword = Register::new(2, ValueType::Int);
    let filtered = Register::new(3, ValueType::ObjectSet);
    let object = Register::new(4, ValueType::Object);
    let amount = Register::new(5, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![region],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![region],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: keyword,
                value: 1,
            },
            Operation::Select {
                out: filtered,
                selector: SelectorKind::ObjectsInSetWithKeyword,
                inputs: vec![objects, keyword],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: amount,
                value: 3,
            },
            Operation::ForEach {
                collection: filtered,
                item: object,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![object, amount],
                }],
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded object damage program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("object damage program decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded object damage program"),
        program
    );
    decoder.finish().expect("complete object damage program");
}

#[test]
fn optional_draw_action_program_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayDrawCards),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::MayDrawCards,
                inputs: vec![player, count],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn player_selection_loop_and_discard_action_round_trip() {
    let players = Register::new(0, ValueType::PlayerSet);
    let player = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let program = Program {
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
                value: 7,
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
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn state_query_and_library_reset_program_round_trip() {
    let object = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let players = Register::new(2, ValueType::PlayerSet);
    let target = Register::new(3, ValueType::Target);
    let land_type = Register::new(4, ValueType::Int);
    let outputs = [
        Register::new(5, ValueType::Int),
        Register::new(6, ValueType::Int),
        Register::new(7, ValueType::Int),
        Register::new(8, ValueType::Int),
        Register::new(9, ValueType::Int),
        Register::new(10, ValueType::Int),
        Register::new(11, ValueType::Int),
    ];
    let target_controller = Register::new(12, ValueType::Player);
    let target_power = Register::new(13, ValueType::Int);
    let chosen_land_type = Register::new(14, ValueType::Int);
    let characteristic_count = Register::new(15, ValueType::Int);
    let object_owner = Register::new(16, ValueType::Player);
    let life_total = Register::new(17, ValueType::Int);
    let target_mana_value = Register::new(18, ValueType::Int);
    let transfer_mode = Register::new(19, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object, player, target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::OwnerQuery,
            Capability::StateQuery,
            Capability::DrawProposal,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::MoveHandsToLibraries),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: transfer_mode,
                value: i64::from(vizier_rules::HandLibraryTransfer::HandAndGraveyard.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::MoveHandsToLibraries,
                inputs: vec![players, transfer_mode],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: land_type,
                value: 1,
            },
            Operation::Query {
                out: outputs[0],
                kind: vizier_rules::QueryKind::ObjectManaValue,
                inputs: vec![object],
            },
            Operation::Query {
                out: outputs[1],
                kind: vizier_rules::QueryKind::ObjectToughness,
                inputs: vec![object],
            },
            Operation::Query {
                out: outputs[2],
                kind: vizier_rules::QueryKind::PlayerHandSize,
                inputs: vec![player],
            },
            Operation::Query {
                out: outputs[3],
                kind: vizier_rules::QueryKind::ControlledBasicLandCount,
                inputs: vec![player, land_type],
            },
            Operation::Query {
                out: outputs[4],
                kind: vizier_rules::QueryKind::PlayerDamageThisTurn,
                inputs: vec![player],
            },
            Operation::Query {
                out: outputs[5],
                kind: vizier_rules::QueryKind::ObjectCounterCount,
                inputs: vec![target, land_type],
            },
            Operation::Query {
                out: outputs[6],
                kind: vizier_rules::QueryKind::CreaturesDiedThisTurn,
                inputs: Vec::new(),
            },
            Operation::Query {
                out: target_controller,
                kind: vizier_rules::QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::Query {
                out: target_power,
                kind: vizier_rules::QueryKind::TargetPower,
                inputs: vec![target],
            },
            Operation::Query {
                out: target_mana_value,
                kind: vizier_rules::QueryKind::TargetManaValue,
                inputs: vec![target],
            },
            Operation::Query {
                out: chosen_land_type,
                kind: vizier_rules::QueryKind::ObjectChosenBasicLandType,
                inputs: vec![object],
            },
            Operation::Query {
                out: characteristic_count,
                kind: vizier_rules::QueryKind::ObjectCharacteristicCount,
                inputs: vec![object, land_type],
            },
            Operation::Query {
                out: object_owner,
                kind: vizier_rules::QueryKind::ObjectOwner,
                inputs: vec![object],
            },
            Operation::Query {
                out: life_total,
                kind: vizier_rules::QueryKind::PlayerLifeTotal,
                inputs: vec![object_owner],
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn ability_activation_count_query_round_trips() {
    let object = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let count = Register::new(2, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: count,
                kind: vizier_rules::QueryKind::AbilityActivationsThisTurn,
                inputs: vec![object, ability],
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn object_attacked_this_turn_query_round_trips() {
    let object = Register::new(0, ValueType::Object);
    let attacked = Register::new(1, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: attacked,
                kind: vizier_rules::QueryKind::ObjectAttackedThisTurn,
                inputs: vec![object],
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn attack_requirement_foundation_round_trips() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let object = Register::new(1, ValueType::Object);
    let active = Register::new(2, ValueType::Player);
    let controlled = Register::new(3, ValueType::ObjectSet);
    let continuous = Register::new(4, ValueType::Bool);
    let target = Register::new(5, ValueType::Target);
    let duration = Register::new(6, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects, object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]),
        operations: vec![
            Operation::Query {
                out: active,
                kind: vizier_rules::QueryKind::ActivePlayer,
                inputs: Vec::new(),
            },
            Operation::Select {
                out: controlled,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![objects, active],
                maximum: 8,
            },
            Operation::Query {
                out: continuous,
                kind: vizier_rules::QueryKind::ObjectContinuouslyControlledBySinceTurnStart,
                inputs: vec![object, active],
            },
            Operation::AsTarget {
                out: target,
                input: active,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ConstCapturedRule {
                out: Register::new(7, ValueType::CapturedRule),
                value: vizier_rules::CapturedRuleKind::AttackIfAble,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs: vec![Register::new(7, ValueType::CapturedRule), target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded attack requirement program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("attack requirement program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded attack requirement program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn subtype_object_set_filters_round_trip() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let subtype = Register::new(1, ValueType::Subtype);
    let walls = Register::new(2, ValueType::ObjectSet);
    let nonwalls = Register::new(3, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::ConstSubtype {
                out: subtype,
                value: "Wall".to_owned(),
            },
            Operation::Select {
                out: walls,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs: vec![objects, subtype],
                maximum: 8,
            },
            Operation::Select {
                out: nonwalls,
                selector: SelectorKind::ObjectsInSetWithoutSubtype,
                inputs: vec![objects, subtype],
                maximum: 8,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded subtype selector program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("subtype selector program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded subtype selector program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn life_paid_mana_permission_action_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let life_cost = Register::new(1, ValueType::Int);
    let mana_kind = Register::new(2, ValueType::Int);
    let mana_amount = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateLifePaidManaPermission,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: life_cost,
                value: 1,
            },
            Operation::ConstInt {
                out: mana_kind,
                value: 5,
            },
            Operation::ConstInt {
                out: mana_amount,
                value: 1,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateLifePaidManaPermission,
                inputs: vec![player, life_cost, mana_kind, mana_amount, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded life-paid mana permission program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("life-paid mana permission program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded life-paid mana permission program"),
        program
    );
    decoder
        .finish()
        .expect("complete life-paid mana permission program");
}

#[test]
fn semantic_operand_program_round_trips() {
    super::converted_cast::tests::converted_cost_codec_preserves_legacy_bytes_and_commits_the_printed_cost();
    super::disturb::tests::disturb_codec_preserves_legacy_bytes_and_commits_the_printed_cost();
    super::escape::tests::escape_codec_preserves_legacy_catalog_and_commits_cost_and_count();
    let controller = Register::new(0, ValueType::Player);
    let region = Register::new(1, ValueType::Region);
    let duration = Register::new(2, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::RegionQuery]),
        operations: vec![
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfCombat,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn schedule_boundary_program_round_trips() {
    schedule_boundary_tests::schedule_boundary_program_round_trips();
}

#[test]
fn schedule_boundary_codec_rejects_unknown_tags() {
    schedule_boundary_tests::schedule_boundary_codec_rejects_unknown_tags();
}

#[test]
fn typed_contribution_program_round_trips() {
    crate::rules_text::vocabulary_tests::angel_characteristic_subtype_has_a_stable_round_trip_tag();
    crate::static_program::assert_selected_type_change_contract();
    for kind in [
        ContributionKind::SetCardName,
        ContributionKind::ChangeCardTypes,
        ContributionKind::SetCreatureType,
    ] {
        let inputs = kind
            .inputs()
            .iter()
            .enumerate()
            .map(|(index, ty)| Register::new(u16::try_from(index).unwrap(), *ty))
            .collect::<Vec<_>>();
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: inputs.clone(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::EmitContribution { kind, inputs },
                Operation::Return,
            ],
        };
        let mut encoder = Encoder::default();
        encode_program(&mut encoder, &program).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_program(&mut decoder).unwrap(), program);
        decoder.finish().unwrap();
    }
    crate::static_program::typed_toxic_decoder_rejects_invalid_operands_and_context();
    crate::static_restriction::blocker_power_decode_requires_the_bound_threshold_operand();
    let color = Register::new(0, ValueType::Int);
    let exempt = Register::new(1, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: color,
                value: 1,
            },
            Operation::ConstBool {
                out: exempt,
                value: true,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ProtectionFromColor,
                inputs: vec![color, exempt],
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn typed_restriction_program_round_trips() {
    crate::case_program::tests::count_decoder_refuses_changed_comparison_or_controller();
    crate::static_library_top_permission::tests::rejects_malformed_permission_programs();
    program_roundtrip::typed_restriction_program_round_trips();
}

#[path = "catalog_program_roundtrip_tests.rs"]
mod program_roundtrip;
