use std::collections::BTreeSet;

use vizier_magic::SemanticPendingSubject;

use super::*;
use crate::wire::recipient_test_games::{OTHER, game, pack, step};

#[path = "recipient_graph_attached_restriction_tests.rs"]
mod attached_restrictions;
#[path = "recipient_graph_day_night_tests.rs"]
mod day_night;
#[path = "recipient_graph_decoder_fixtures.rs"]
mod decoder_fixtures;
#[path = "recipient_graph_dredge_tests.rs"]
mod dredge;
use decoder_fixtures::{
    battlefield_fixture, battlefield_spell_fixture, reach, spell, spell_fixture,
};

#[path = "recipient_graph_continuation_tests.rs"]
mod continuations;
#[path = "recipient_graph_random_blocks_tests.rs"]
mod random_blocks;
#[path = "recipient_graph_retired_resolver_tests.rs"]
mod retired_resolver;
#[path = "recipient_graph_target_tests.rs"]
mod targets;

#[path = "recipient_graph_payment_tests.rs"]
mod payments;

#[path = "recipient_graph_feature_coverage.rs"]
mod feature_coverage;
use feature_coverage::features;

#[test]
fn random_game_graphs_round_trip_exactly() {
    let pack = pack();
    let mut found = BTreeSet::new();
    let mut checked = 0;
    for seed in 0..3_u8 {
        let mut engine = game(&pack, seed);
        let mut state = u64::from(seed) * 7919 + 1;
        for index in 0..240_u64 {
            if engine.project(PlayerId(1)).terminal.is_some() {
                break;
            }
            for viewer in [PlayerId(1), PlayerId(2)] {
                let Ok(graph) = engine.semantic_reference_graph(viewer) else {
                    continue;
                };
                let bytes = encode_reference_graph(&graph).expect("encode");
                assert_eq!(
                    decode_reference_graph(&bytes, &pack).expect("decode"),
                    graph,
                    "game {seed} step {index}"
                );
                features(&graph, &mut found);
                checked += 1;
            }
            if !step(&mut engine, &mut state, 1_000 + index) {
                break;
            }
        }
    }
    eprintln!("checked {checked} graphs; families {found:?}");
    for family in [
        "stack", "spell", "combat", "pending", "effects", "mana", "targets",
    ] {
        assert!(found.contains(family), "{family} never reached: {found:?}");
    }
}

fn rejection(pack: &CardPack, message: &proto::ReferenceGraph) -> WireErrorKind {
    decode_reference_graph(&message.encode_to_vec(), pack)
        .expect_err("rejected")
        .kind
}

#[test]
fn graph_decoding_rejects_other_schemas_packs_and_sizes() {
    let (pack, message) = spell_fixture();
    for retired in 26..SemanticReferenceGraph::SCHEMA_VERSION {
        let mut old = message.clone();
        old.graph_schema = retired;
        assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    }
    let mut other = message.clone();
    other.graph_schema += 1;
    assert_eq!(rejection(&pack, &other), WireErrorKind::UnsupportedVersion);
    let mut layout = message.clone();
    layout.codec_version += 1;
    assert_eq!(rejection(&pack, &layout), WireErrorKind::UnsupportedVersion);
    for retired in 1..RECIPIENT_GRAPH_CODEC_VERSION {
        layout.codec_version = retired;
        assert_eq!(rejection(&pack, &layout), WireErrorKind::UnsupportedVersion);
    }
    let foreign = CardPack::from_json_lines(OTHER).expect("pack");
    assert_eq!(rejection(&foreign, &message), WireErrorKind::HashMismatch);
    let mut short = message.clone();
    short.cardpack_hash.pop();
    assert_eq!(rejection(&pack, &short), WireErrorKind::InvalidHash);
    let oversized = vec![0; MAXIMUM_RECIPIENT_GRAPH_BYTES + 1];
    assert_eq!(
        decode_reference_graph(&oversized, &pack)
            .expect_err("oversized")
            .kind,
        WireErrorKind::MessageTooLarge
    );
    assert_eq!(
        decode_reference_graph(&[0xff], &pack)
            .expect_err("malformed")
            .kind,
        WireErrorKind::MalformedProtobuf
    );
    let mut missing = message;
    missing.history = None;
    assert_eq!(rejection(&pack, &missing), WireErrorKind::MissingField);
}

#[test]
fn opaque_face_down_rows_cannot_carry_a_card_representation() {
    let (pack, message) = spell_fixture();
    let mut graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("graph");
    graph.stack[0].spell.as_mut().expect("spell").representation =
        SemanticRowRepresentation::OpaqueFaceDown(SemanticOpaqueFaceDown {
            rule: vizier_magic::state::RuleTag(52),
            cast_method: Some(vizier_magic::state::RuleTag(52)),
            mask_payment: Some(vec![vizier_magic::SemanticMaskMana {
                kind: vizier_magic::state::ManaKind::Blue,
                amount: vizier_core::CheckedI64::new(4),
                snow: false,
                restrictions: Vec::new(),
            }]),
        });
    let bytes = encode_reference_graph(&graph).expect("opaque graph");
    let encoded = proto::ReferenceGraph::decode(&*bytes).expect("message");
    let row = encoded.stack[0].spell.as_ref().expect("spell");
    assert!(row.representation.is_none());
    assert!(row.opaque_face_down.is_some());
    assert_eq!(
        decode_reference_graph(&bytes, &pack).expect("decode"),
        graph
    );

    let mut both = encoded.clone();
    both.stack[0].spell.as_mut().unwrap().representation = message.stack[0]
        .spell
        .as_ref()
        .unwrap()
        .representation
        .clone();
    assert_eq!(rejection(&pack, &both), WireErrorKind::InvalidDomain);
    let mut missing_payment = encoded.clone();
    missing_payment.stack[0]
        .spell
        .as_mut()
        .unwrap()
        .opaque_face_down
        .as_mut()
        .unwrap()
        .mask_payment = None;
    assert_eq!(
        rejection(&pack, &missing_payment),
        WireErrorKind::InvalidDomain
    );
    let mut zero_payment = encoded.clone();
    zero_payment.stack[0]
        .spell
        .as_mut()
        .unwrap()
        .opaque_face_down
        .as_mut()
        .unwrap()
        .mask_payment
        .as_mut()
        .unwrap()
        .units[0]
        .amount = 0;
    assert_eq!(
        rejection(&pack, &zero_payment),
        WireErrorKind::InvalidDomain
    );
    let mut neither = encoded;
    neither.stack[0].spell.as_mut().unwrap().opaque_face_down = None;
    assert_eq!(rejection(&pack, &neither), WireErrorKind::InvalidDomain);
    let mut invalid_profile = message;
    invalid_profile.stack[0]
        .spell
        .as_mut()
        .unwrap()
        .representation = None;
    invalid_profile.stack[0]
        .spell
        .as_mut()
        .unwrap()
        .opaque_face_down = Some(proto::OpaqueFaceDown {
        rule: 52,
        cast_method: None,
        mask_payment: Some(mtg::FaceDownMaskPayment { units: Vec::new() }),
    });
    assert_eq!(
        rejection(&pack, &invalid_profile),
        WireErrorKind::InvalidDomain
    );
}

#[test]
fn ordered_references_require_schema_27_and_round_trip() {
    let (pack, message) = spell_fixture();
    assert_eq!(message.codec_version, super::RECIPIENT_GRAPH_CODEC_VERSION);
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    let mut graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("graph");
    // Codec coverage, not a root-construction claim: the graph constructor
    // separately validates row closure and announcement semantics.
    let present =
        SemanticReferenceTarget::Object(SemanticObjectReference::Present(graph.stack[0].object));
    let retained = SemanticReferenceTarget::Object(SemanticObjectReference::Snapshot(
        SemanticSnapshotHandle(3),
    ));
    let ordered = vec![retained, present, retained];
    graph.stack[0].references.ordered = ordered.clone();
    graph.stack[0]
        .spell
        .as_mut()
        .expect("spell")
        .references
        .ordered = ordered.clone();
    graph.ability_snapshots.push(SemanticAbilitySnapshot {
        handle: SemanticAbilityHandle(9),
        references: graph.stack[0].references.clone(),
    });
    let bytes = encode_reference_graph(&graph).expect("encode selections");
    assert_eq!(
        decode_reference_graph(&bytes, &pack).expect("decode"),
        graph
    );
    let mut selected = proto::ReferenceGraph::decode(&*bytes).expect("message");
    let references = selected.stack[0].references.as_ref().expect("references");
    assert_eq!(references.ordered.len(), ordered.len());
    assert_eq!(references.ordered[0], references.ordered[2]);
    assert_ne!(references.ordered[0], references.ordered[1]);

    // Schema 26 did not establish whether an omitted ordered field was empty.
    // Neither an old empty payload nor a mislabeled new one may be accepted.
    let mut legacy = message;
    legacy.graph_schema = 26;
    assert!(
        legacy.stack[0]
            .references
            .as_ref()
            .unwrap()
            .ordered
            .is_empty()
    );
    assert_eq!(rejection(&pack, &legacy), WireErrorKind::UnsupportedVersion);
    selected.graph_schema = 26;
    assert_eq!(
        rejection(&pack, &selected),
        WireErrorKind::UnsupportedVersion
    );

    // Ordered selections use the same checked identity mapping as targets.
    selected.graph_schema = SemanticReferenceGraph::SCHEMA_VERSION;
    selected.stack[0].references.as_mut().unwrap().ordered[0].kind = None;
    assert_eq!(rejection(&pack, &selected), WireErrorKind::MissingField);
}

#[test]
fn scenario_inventory_round_trips_with_visible_origin_handle() {
    let (pack, message) = spell_fixture();
    let mut graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("graph");
    let row = graph.stack[0].spell.as_ref().expect("spell row");
    graph
        .scenario_cards
        .push(vizier_magic::SemanticScenarioCard {
            slot: 0,
            owner: row.owner,
            definition: row
                .representation
                .card_definition()
                .expect("physical spell"),
            handle: Some(row.handle),
        });
    let bytes = encode_reference_graph(&graph).expect("encode");
    assert_eq!(
        decode_reference_graph(&bytes, &pack).expect("decode"),
        graph
    );
    let mut malformed = proto::ReferenceGraph::decode(&*bytes).expect("wire graph");
    malformed.scenario_cards[0].slot = 1;
    assert_eq!(rejection(&pack, &malformed), WireErrorKind::InvalidDomain);
    malformed.scenario_cards[0].slot = 0;
    malformed.scenario_cards[0].definition = u32::MAX;
    assert_eq!(
        rejection(&pack, &malformed),
        WireErrorKind::InvalidContentReference
    );
}

#[test]
fn pending_spell_modes_round_trip_without_private_cursor_fences() {
    let (pack, mut message) = spell_fixture();
    let spell = message.stack[0].object;
    message.pending = true;
    message.pending_modes = Some(proto::PendingModes {
        waiver_declined: false,
        offered_cost_ability: None,
        suspended_payment: None,
        mana_ability: None,
        collect_evidence: None,
        gift: None,
        cast_face: None,
        subject: spell,
        subject_kind: 2,
        ability_ordinal: None,
        command_player: 2,
        decision_player: 1,
        minimum: 1,
        maximum: 1,
        modes: vec![3, 5],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("pending modes");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    message.pending_modes.as_mut().expect("modes").subject = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn rules_history_requires_current_schema_and_round_trips() {
    super::proliferate::tests::modal_proliferate_position_round_trips_and_refuses_invalid_positions(
    );
    crate::wire::infusion_tests::life_gain_history_round_trips();
    crate::wire::infusion_tests::life_gain_fold_checkpoint_round_trips();
    crate::wire::celebration_tests::entry_history_round_trips();
    crate::wire::valiant_tests::friendly_target_history_round_trips();
    crate::wire::celebration_tests::entry_fold_checkpoint_round_trips();
    crate::wire::revolt_tests::departure_history_round_trips();
    crate::wire::revolt_tests::departure_fold_checkpoint_round_trips();
    let (pack, message) = reach(|graph| !graph.rules_history.is_empty());
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("graph");
    assert!(!graph.rules_history.is_empty());
    let bytes = encode_reference_graph(&graph).expect("encode");
    assert_eq!(
        decode_reference_graph(&bytes, &pack).expect("decode"),
        graph
    );
    // The predecessor schema had no history; absence cannot mean no past.
    let mut legacy = message.clone();
    legacy.graph_schema = SemanticReferenceGraph::SCHEMA_VERSION - 1;
    assert_eq!(rejection(&pack, &legacy), WireErrorKind::UnsupportedVersion);
    let mut scoped = message;
    scoped.rules_history[0].flow = Some(vizier_protocol::vizier::mtg::v2::EntityId {
        slot: 9,
        generation: 1,
    });
    assert_eq!(rejection(&pack, &scoped), WireErrorKind::InvalidId);
}

#[test]
fn graph_decoding_rejects_identities_no_graph_produces() {
    use proto::target::Kind;
    use vizier_protocol::vizier::mtg::v2::object_reference::Kind as Reference;
    let (pack, message) = spell_fixture();
    let mut unnamed = message.clone();
    unnamed.stack[0].object = 0;
    assert_eq!(rejection(&pack, &unnamed), WireErrorKind::InvalidId);
    let mut region = message;
    region.regions[0].handle = 0;
    assert_eq!(rejection(&pack, &region), WireErrorKind::InvalidId);

    let (pack, targeted) = decoder_fixtures::public_effect_target_fixture();
    let mut scoped = targeted.clone();
    scoped.effects[0].game = Some(vizier_protocol::vizier::mtg::v2::GameInstanceId { value: 7 });
    assert_eq!(rejection(&pack, &scoped), WireErrorKind::InvalidId);
    let mut targeted = targeted;
    let target = targeted
        .stack
        .iter_mut()
        .flat_map(|entry| {
            entry
                .references
                .as_mut()
                .expect("references")
                .target_groups
                .iter_mut()
        })
        .flat_map(|group| group.targets.iter_mut())
        .find_map(|target| match &mut target.kind {
            Some(Kind::Object(reference)) => Some(reference),
            _ => None,
        })
        .expect("object target");
    let Some(Reference::Live(id)) = &mut target.kind else {
        panic!("live target");
    };
    id.generation = 3;
    assert_eq!(rejection(&pack, &targeted), WireErrorKind::InvalidId);
}

#[test]
fn pending_cast_modes_require_current_schema_and_round_trip() {
    let (pack, mut message) = spell_fixture();
    message.pending = true;
    message.pending_modes = Some(proto::PendingModes {
        waiver_declined: false,
        offered_cost_ability: None,
        suspended_payment: None,
        mana_ability: None,
        collect_evidence: None,
        gift: None,
        cast_face: None,
        subject: message.stack[0].object,
        subject_kind: 1,
        ability_ordinal: None,
        command_player: 1,
        decision_player: 1,
        minimum: 1,
        maximum: 1,
        modes: vec![1, 2],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("pending cast");
    assert!(matches!(
        graph.pending_modes.as_ref().expect("modes").subject,
        SemanticPendingSubject::Cast(_)
    ));
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    message.graph_schema = 39;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn ability_modes_require_schema_40_and_activation_ordinal() {
    let (pack, mut message) = spell_fixture();
    message.pending = true;
    message.pending_modes = Some(proto::PendingModes {
        waiver_declined: false,
        offered_cost_ability: None,
        suspended_payment: None,
        mana_ability: None,
        collect_evidence: None,
        gift: None,
        cast_face: None,
        subject: message.stack[0].object,
        subject_kind: 4,
        ability_ordinal: Some(2),
        command_player: 1,
        decision_player: 1,
        minimum: 1,
        maximum: 1,
        modes: vec![0, 1],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("ability modes");
    assert!(matches!(
        graph.pending_modes.as_ref().expect("modes").subject,
        SemanticPendingSubject::ActivatedAbility {
            ability_ordinal: 2,
            ..
        }
    ));
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    message
        .pending_modes
        .as_mut()
        .expect("modes")
        .ability_ordinal = None;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
    message
        .pending_modes
        .as_mut()
        .expect("modes")
        .ability_ordinal = Some(2);
    message.graph_schema = 39;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn pending_entry_values_reject_nonpublic_choice_types() {
    let (pack, mut message) = spell_fixture();
    message.pending = true;
    message.pending_entry_values = Some(proto::PendingEntryValues {
        effect_entry: true,
        entry_integers: Vec::new(),
        prior_choices: vec![proto::EntryValueChoice {
            selected: Some(mtg::TypedValue {
                kind: Some(mtg::typed_value::Kind::Color(mtg::Color::Blue as i32)),
            }),
        }],
        land_play: false,
        land_face: None,
        land_copy: None,
        spell: message.stack[0].object,
        command_player: 2,
        decision_player: 1,
        chosen: vec![proto::EntryValueChoice {
            selected: Some(mtg::TypedValue {
                kind: Some(mtg::typed_value::Kind::Color(mtg::Color::Red as i32)),
            }),
        }],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("entry values");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut invalid_prior = message.clone();
    invalid_prior
        .pending_entry_values
        .as_mut()
        .expect("entry")
        .prior_choices[0]
        .selected = Some(mtg::TypedValue {
        kind: Some(mtg::typed_value::Kind::Boolean(true)),
    });
    assert_eq!(
        rejection(&pack, &invalid_prior),
        WireErrorKind::InvalidDomain
    );
    message.pending_entry_values.as_mut().expect("entry").chosen[0].selected =
        Some(mtg::TypedValue {
            kind: Some(mtg::typed_value::Kind::Boolean(true)),
        });
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

#[test]
fn pending_payment_requires_schema_34_and_round_trips_announcement() {
    crate::wire::object::assert_casualty_choices_contract();
    crate::wire::casualty_payment::tests::election_roundtrip_and_unknown_tag_refusal();
    super::casualty_tests::paid_election_roundtrips_and_unknown_tags_refuse();
    crate::wire::offspring_cost::tests::election_roundtrip_and_unknown_tag_refusal();
    super::announcements::offspring_tests::paid_election_roundtrips_and_unknown_recipient_tag_refuses();
    payments::round_trips_announcement();
}

#[test]
fn payment_sources_require_current_schema_and_valid_handles() {
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    let mut announcement = message.stack[0].references.clone().expect("references");
    announcement.source = None;
    announcement.paid_cost = None;
    announcement.activated = None;
    announcement.triggered = None;
    message.pending_payment = Some(proto::PendingPayment {
        assist: None,
        instruction_payment: false,
        mode_position: None,
        cast_face: None,
        combat_declaration: None,
        subject: message.stack[0].object,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        announcement: Some(announcement),
        selected_sources: vec![proto::SelectedManaSource {
            source: message.battlefield[0].handle,
            ability_ordinal: 0,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
            mana_combination: None,
        }],
        source_rewards: Vec::new(),
        selected_special_sources: Vec::new(),
        selected_floating: Vec::new(),
        offered_sources: Vec::new(),
        offered_special_sources: Vec::new(),
        offered_sacrifices: Vec::new(),
        offered_counters: Vec::new(),
        choosable_floating: Vec::new(),
        cancelable: false,
        remaining: Vec::new(),
        mana_ability: None,
        ability_ordinal: None,
        drawn_card_life_queue: Vec::new(),
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("payment");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut legacy = message.clone();
    legacy.graph_schema = 34;
    assert_eq!(rejection(&pack, &legacy), WireErrorKind::UnsupportedVersion);
    message
        .pending_payment
        .as_mut()
        .expect("payment")
        .selected_sources[0]
        .source = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    let handle = message.battlefield[0].handle;
    let payment = message.pending_payment.as_mut().expect("payment");
    payment.selected_sources[0].source = handle;
    payment.offered_sources = payment.selected_sources.clone();
    payment.offered_sacrifices = vec![handle];
    payment.remaining = vec![mtg::ManaRequirement {
        kind: mtg::ManaRequirementKind::Generic as i32,
        amount: 2,
    }];
    let offered = decode_reference_graph(&message.encode_to_vec(), &pack).expect("offered payment");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&offered).expect("encode"), &pack)
            .expect("decode"),
        offered
    );
    let mut old = message.clone();
    old.graph_schema = 84;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    let mut invalid_remaining = message.clone();
    invalid_remaining
        .pending_payment
        .as_mut()
        .expect("payment")
        .remaining[0]
        .amount = -1;
    assert_eq!(
        rejection(&pack, &invalid_remaining),
        WireErrorKind::InvalidDomain
    );
    message
        .pending_payment
        .as_mut()
        .expect("payment")
        .offered_sacrifices[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    message
        .pending_payment
        .as_mut()
        .expect("payment")
        .offered_sacrifices = vec![handle; vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES + 1];
    assert_eq!(rejection(&pack, &message), WireErrorKind::OutOfRange);
}

#[test]
fn activated_ability_payment_requires_schema_39_and_ordinal() {
    let (pack, mut message) = battlefield_fixture();
    message.pending = true;
    message.pending_payment = Some(proto::PendingPayment {
        assist: None,
        instruction_payment: false,
        mode_position: None,
        cast_face: None,
        combat_declaration: None,
        subject: message.battlefield[0].handle,
        subject_kind: 4,
        command_player: 1,
        decision_player: 1,
        announcement: Some(proto::References {
            choices: Some(proto::Choices::default()),
            ..Default::default()
        }),
        selected_sources: vec![],
        source_rewards: Vec::new(),
        selected_special_sources: Vec::new(),
        selected_floating: Vec::new(),
        offered_sources: Vec::new(),
        offered_special_sources: Vec::new(),
        offered_sacrifices: Vec::new(),
        offered_counters: Vec::new(),
        choosable_floating: Vec::new(),
        cancelable: false,
        remaining: Vec::new(),
        mana_ability: None,
        ability_ordinal: Some(0),
        drawn_card_life_queue: Vec::new(),
    });
    let graph =
        decode_reference_graph(&message.encode_to_vec(), &pack).expect("activation payment");
    assert_eq!(
        graph.pending_payment.as_ref().expect("payment").subject,
        SemanticPendingSubject::ActivatedAbility {
            source: AnalysisHandle(message.battlefield[0].handle),
            ability_ordinal: 0,
        }
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut suspended = message.clone();
    suspended.pending_payment.as_mut().unwrap().mana_ability = Some(proto::SuspendedManaAbility {
        next_mana_trigger: None,
        activation: Some(proto::SelectedManaSource {
            source: message.battlefield[0].handle,
            ability_ordinal: 0,
            mana_kind: Some(mtg::ManaKind::Blue as i32),
            sacrifice: None,
            counters_removed: None,
            mana_combination: None,
        }),
        triggered_mana: Some(proto::TriggeredManaSelections {
            selections: Vec::new(),
        }),
    });
    let bound = decode_reference_graph(&suspended.encode_to_vec(), &pack).expect("suspended mana");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&bound).expect("encode"), &pack)
            .expect("decode"),
        bound
    );
    assert!(
        bound
            .pending_payment
            .unwrap()
            .mana_ability
            .unwrap()
            .triggered_mana
            .is_some()
    );
    suspended.graph_schema = 57;
    assert_eq!(
        rejection(&pack, &suspended),
        WireErrorKind::UnsupportedVersion
    );
    let mut old = message.clone();
    old.graph_schema = 38;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_payment
        .as_mut()
        .expect("payment")
        .ability_ordinal = None;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

#[test]
fn pending_variables_require_schema_36_and_announcement() {
    let (pack, mut message) = spell_fixture();
    message.pending = true;
    let mut announcement = message.stack[0].references.clone().expect("references");
    announcement.source = None;
    announcement.paid_cost = None;
    announcement.activated = None;
    announcement.triggered = None;
    message.pending_variables = Some(proto::PendingVariables {
        entry_values: Vec::new(),
        effect_entry: false,
        entry_integers: Vec::new(),
        prior: Vec::new(),
        cast_face: None,
        subject: message.stack[0].object,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        variables: vec![proto::VariableBound {
            allowed_values: Vec::new(),
            id: 0,
            minimum: 0,
            maximum: 3,
        }],
        announcement: Some(announcement),
        mana_ability: None,
        ability_ordinal: None,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("variables");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old_schema = message.clone();
    old_schema.graph_schema = 35;
    assert_eq!(
        rejection(&pack, &old_schema),
        WireErrorKind::UnsupportedVersion
    );
    message
        .pending_variables
        .as_mut()
        .expect("variables")
        .announcement = None;
    assert_eq!(rejection(&pack, &message), WireErrorKind::MissingField);
}

#[test]
fn activated_ability_choices_require_schema_41_and_ordinal() {
    let (pack, mut message) = battlefield_fixture();
    message.pending = true;
    let source = message.battlefield[0].handle;
    let announcement = message.battlefield[0]
        .references
        .clone()
        .expect("references");
    message.pending_variables = Some(proto::PendingVariables {
        entry_values: Vec::new(),
        effect_entry: false,
        entry_integers: Vec::new(),
        prior: Vec::new(),
        cast_face: None,
        subject: source,
        subject_kind: 4,
        command_player: 1,
        decision_player: 1,
        variables: vec![proto::VariableBound {
            allowed_values: Vec::new(),
            id: 0,
            minimum: 0,
            maximum: 3,
        }],
        announcement: Some(announcement.clone()),
        mana_ability: None,
        ability_ordinal: Some(0),
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("variables");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    assert_eq!(
        graph.pending_variables.as_ref().expect("variables").subject,
        SemanticPendingSubject::ActivatedAbility {
            source: AnalysisHandle(source),
            ability_ordinal: 0,
        }
    );
    let mut suspended = message.clone();
    suspended.pending_variables.as_mut().unwrap().mana_ability =
        Some(proto::SuspendedManaAbility {
            next_mana_trigger: None,
            activation: Some(proto::SelectedManaSource {
                source,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
                mana_combination: None,
            }),
            triggered_mana: None,
        });
    let bound = decode_reference_graph(&suspended.encode_to_vec(), &pack).expect("suspended mana");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&bound).expect("encode"), &pack)
            .expect("decode"),
        bound
    );
    suspended.graph_schema = 57;
    assert_eq!(
        rejection(&pack, &suspended),
        WireErrorKind::UnsupportedVersion
    );
    let mut old = message.clone();
    old.graph_schema = 40;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_variables
        .as_mut()
        .expect("variables")
        .ability_ordinal = None;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);

    message.pending_variables = None;
    message.pending_targets = Some(proto::PendingTargets {
        ordered_triggers: Vec::new(),
        entry_aura: None,
        entry_mode_position: None,
        entry_values: Vec::new(),
        entry_integers: Vec::new(),
        entry_defenders: Vec::new(),
        purpose: 1,
        cast_face: None,
        subject: source,
        subject_kind: 4,
        command_player: 1,
        decision_player: 1,
        groups: vec![],
        announcement: Some(announcement),
        ability_ordinal: Some(0),
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("targets");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    assert_eq!(
        graph.pending_targets.as_ref().expect("targets").subject,
        SemanticPendingSubject::ActivatedAbility {
            source: AnalysisHandle(source),
            ability_ordinal: 0,
        }
    );
    let mut old = message.clone();
    old.graph_schema = 40;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_targets
        .as_mut()
        .expect("targets")
        .ability_ordinal = None;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
    let targets = message.pending_targets.as_mut().expect("targets");
    targets.subject_kind = 2;
    targets.ability_ordinal = Some(0);
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

#[test]
fn evaluated_discard_origins_require_schema_104() {
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    message.pending_object_choice = Some(proto::PendingObjectChoice {
        cloak_mode_position: None,
        ability_ordinal: None,
        subject: message.stack[0].object,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        candidates: vec![message.battlefield[0].handle],
        chosen: vec![],
        inspected: vec![],
        origin: 2,
        connive_occurrence: 0,
        populate_remaining: 0,
        ordered_inspection: vec![],
        explicit_look: false,
        retained_candidates: Vec::new(),
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("discard choice");
    assert_eq!(
        graph.pending_object_choice.as_ref().expect("choice").origin,
        vizier_magic::SemanticObjectChoiceOrigin::EvaluatedDiscard,
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph,
    );
    message.graph_schema = 103;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn resolution_object_choices_require_schema_44_and_bound_handles() {
    attached_restrictions::static_ability_choices_preserve_the_ordinal_and_refuse_other_shapes();
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    let subject = message.stack[0].object;
    let candidate = message.battlefield[0].handle;
    message.pending_object_choice = Some(proto::PendingObjectChoice {
        cloak_mode_position: None,
        subject,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        candidates: vec![candidate],
        ..Default::default()
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("object choice");
    assert_eq!(
        graph
            .pending_object_choice
            .as_ref()
            .expect("choice")
            .subject,
        SemanticPendingSubject::ResolutionSpell(AnalysisHandle(subject))
    );
    let mut evaluated = message.clone();
    evaluated
        .pending_object_choice
        .as_mut()
        .expect("choice")
        .origin = 1;
    let evaluated =
        decode_reference_graph(&evaluated.encode_to_vec(), &pack).expect("evaluated source choice");
    assert_eq!(
        evaluated
            .pending_object_choice
            .as_ref()
            .expect("choice")
            .origin,
        vizier_magic::SemanticObjectChoiceOrigin::EvaluatedSource
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&evaluated).expect("encode"), &pack)
            .expect("decode"),
        evaluated
    );
    let mut unknown_origin = message.clone();
    unknown_origin
        .pending_object_choice
        .as_mut()
        .expect("choice")
        .origin = 5;
    assert_eq!(
        rejection(&pack, &unknown_origin),
        WireErrorKind::InvalidDomain
    );
    let forest_definition = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .expect("Forest")
        .index();
    let mut inspected = message.clone();
    inspected
        .pending_object_choice
        .as_mut()
        .expect("choice")
        .inspected
        .push(proto::InspectedLibraryCard {
            handle: candidate,
            definition: forest_definition,
            owner: 1,
            depth: None,
            perpetual: Vec::new(),
        });
    let inspected = decode_reference_graph(&inspected.encode_to_vec(), &pack).expect("inspection");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&inspected).expect("encode"), &pack)
            .expect("decode"),
        inspected
    );
    let mut opponent_inspection = message.clone();
    opponent_inspection
        .pending_object_choice
        .as_mut()
        .expect("choice")
        .inspected
        .push(proto::InspectedLibraryCard {
            handle: candidate,
            definition: forest_definition,
            owner: 2,
            depth: None,
            perpetual: Vec::new(),
        });
    let opponent_inspection =
        decode_reference_graph(&opponent_inspection.encode_to_vec(), &pack).expect("opponent");
    assert_eq!(
        decode_reference_graph(
            &encode_reference_graph(&opponent_inspection).expect("encode"),
            &pack
        )
        .expect("decode"),
        opponent_inspection
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut selected = message.clone();
    selected
        .pending_object_choice
        .as_mut()
        .expect("choice")
        .chosen = vec![candidate];
    let selected = decode_reference_graph(&selected.encode_to_vec(), &pack).expect("chosen");
    assert_eq!(
        selected.pending_object_choice.expect("choice").chosen,
        [AnalysisHandle(candidate)]
    );
    let mut old = message.clone();
    old.graph_schema = 75;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_object_choice
        .as_mut()
        .expect("choice")
        .candidates[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    let choice = message.pending_object_choice.as_mut().expect("choice");
    choice.candidates[0] = candidate;
    choice.subject_kind = 4;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
    {
        let choice = message.pending_object_choice.as_mut().expect("choice");
        choice.subject_kind = 2;
        choice.inspected.push(proto::InspectedLibraryCard {
            handle: candidate,
            definition: u32::MAX,
            owner: 1,
            depth: None,
            perpetual: Vec::new(),
        });
    }
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::InvalidContentReference
    );
    {
        let choice = message.pending_object_choice.as_mut().expect("choice");
        choice.inspected[0].definition = forest_definition;
        choice.inspected[0].handle = 0;
    }
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn text_word_continuation_requires_schema_44_and_bound_target() {
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    let subject = message.stack[0].object;
    let target = message.battlefield[0].handle;
    message.pending_text_word = Some(proto::PendingTextWord {
        subject,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        target,
        domain: encode_text_word_domain(vizier_content_magic::TextWordDomain::Color),
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("text word");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 43;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_text_word
        .as_mut()
        .expect("text word")
        .target = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    let choice = message.pending_text_word.as_mut().expect("text word");
    choice.target = target;
    choice.domain = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::UnknownEnum);
    message
        .pending_text_word
        .as_mut()
        .expect("text word")
        .domain = encode_text_word_domain(vizier_content_magic::TextWordDomain::Color);
    message
        .pending_text_word
        .as_mut()
        .expect("text word")
        .subject_kind = 4;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

#[test]
fn forced_mana_choice_requires_schema_45_and_bound_lands() {
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    let subject = message.stack[0].object;
    let land = message.battlefield[0].handle;
    message.pending_mana_ability_choice = Some(proto::PendingManaAbilityChoice {
        subject,
        command_player: 1,
        decision_player: 2,
        lands: vec![land],
        selected_sources: vec![proto::SelectedManaSource {
            source: land,
            ability_ordinal: 0,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
            mana_combination: None,
        }],
        candidates: vec![proto::SelectedManaSource {
            source: land,
            ability_ordinal: 0,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
            mana_combination: None,
        }],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("mana choice");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 44;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_mana_ability_choice
        .as_mut()
        .expect("mana choice")
        .lands[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    {
        let choice = message
            .pending_mana_ability_choice
            .as_mut()
            .expect("mana choice");
        choice.lands[0] = land;
        choice.selected_sources[0].source = 0;
    }
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    {
        let choice = message
            .pending_mana_ability_choice
            .as_mut()
            .expect("mana choice");
        choice.selected_sources[0].source = land;
        choice.candidates[0].source = 0;
    }
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    message
        .pending_mana_ability_choice
        .as_mut()
        .expect("mana choice")
        .candidates[0]
        .source = land;
    message.graph_schema = 81;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
    message.graph_schema = crate::SemanticReferenceGraph::SCHEMA_VERSION;
    message
        .pending_mana_ability_choice
        .as_mut()
        .expect("mana choice")
        .candidates
        .clear();
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

#[test]
fn tap_state_continuation_requires_schema_46_and_bound_target() {
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    let subject = message.stack[0].object;
    let target = message.battlefield[0].handle;
    message.pending_tap_state = Some(proto::PendingTapState {
        subject,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        target,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("tap state");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 45;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_tap_state
        .as_mut()
        .expect("tap state")
        .target = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    let choice = message.pending_tap_state.as_mut().expect("tap state");
    choice.target = target;
    choice.subject_kind = 4;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

#[test]
fn evaluated_library_top_groups_require_schema_105() {
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    let subject = message.stack[0].object;
    message.pending_object_group = Some(proto::PendingObjectGroup {
        completed_sacrifice_slots: Vec::new(),
        optional_sacrifice_or_damage: false,
        mandatory_payment: false,
        mode_position: None,
        resource_payment: None,
        prior_placements: Vec::new(),
        subject,
        combat_declaration: None,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        source: Some(subject),
        kind: encode_object_group_choice_kind(crate::ObjectGroupChoiceKind::CleanupDiscard),
        minimum: 1,
        maximum: 1,
        ordered: true,
        candidates: vec![message.battlefield[0].handle],
        inspected: vec![],
        prior: vec![],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("ordered group");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph,
    );
    message.graph_schema = 104;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn object_group_history_binds_choice_players_and_candidates() {
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    let subject = message.stack[0].object;
    let candidate = message.battlefield[0].handle;
    message.pending_object_group = Some(proto::PendingObjectGroup {
        completed_sacrifice_slots: Vec::new(),
        optional_sacrifice_or_damage: false,
        mandatory_payment: false,
        mode_position: None,
        resource_payment: None,
        prior_placements: Vec::new(),
        subject,
        combat_declaration: None,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        source: Some(subject),
        kind: encode_object_group_choice_kind(crate::ObjectGroupChoiceKind::CostPayment),
        minimum: 0,
        maximum: 1,
        ordered: false,
        candidates: vec![candidate],
        inspected: vec![],
        prior: vec![proto::PriorObjectGroup {
            decision_player: 1,
            source: Some(subject),
            kind: encode_object_group_choice_kind(
                crate::ObjectGroupChoiceKind::SacrificePermanents,
            ),
            minimum: 1,
            maximum: 1,
            ordered: false,
            candidates: vec![candidate],
            selected: vec![candidate],
        }],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("object group");
    assert_eq!(
        graph.pending_object_group.as_ref().expect("group").prior[0].decision_player,
        PlayerId(1)
    );
    let mut missing_subject = message.clone();
    missing_subject
        .pending_object_group
        .as_mut()
        .expect("group")
        .prior[0]
        .decision_player = 0;
    assert_eq!(rejection(&pack, &missing_subject), WireErrorKind::InvalidId);
    let mut old_subject = message.clone();
    old_subject.graph_schema = 87;
    assert_eq!(
        rejection(&pack, &old_subject),
        WireErrorKind::UnsupportedVersion
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let forest_definition = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .expect("Forest")
        .index();
    let mut inspected = message.clone();
    inspected
        .pending_object_group
        .as_mut()
        .expect("group")
        .inspected
        .push(proto::InspectedLibraryCard {
            handle: candidate,
            definition: forest_definition,
            owner: 2,
            depth: None,
            perpetual: Vec::new(),
        });
    let decoded = decode_reference_graph(&inspected.encode_to_vec(), &pack).expect("inspection");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&decoded).expect("encode"), &pack)
            .expect("decode"),
        decoded
    );
    inspected.graph_schema = 76;
    assert_eq!(
        rejection(&pack, &inspected),
        WireErrorKind::UnsupportedVersion
    );
    inspected.graph_schema = crate::SemanticReferenceGraph::SCHEMA_VERSION;
    inspected
        .pending_object_group
        .as_mut()
        .expect("group")
        .inspected[0]
        .definition = u32::MAX;
    assert_eq!(
        rejection(&pack, &inspected),
        WireErrorKind::InvalidContentReference
    );
    let mut old = message.clone();
    old.graph_schema = 47;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_object_group
        .as_mut()
        .expect("group")
        .candidates[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    {
        let group = message.pending_object_group.as_mut().expect("group");
        group.candidates[0] = candidate;
        group.kind = 0;
    }
    assert_eq!(rejection(&pack, &message), WireErrorKind::UnknownEnum);
    let group = message.pending_object_group.as_mut().expect("group");
    group.kind = encode_object_group_choice_kind(crate::ObjectGroupChoiceKind::CostPayment);
    group.prior[0].selected[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[path = "recipient_graph_late_tests.rs"]
mod later;
