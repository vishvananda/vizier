use super::*;
#[path = "recipient_graph_component_choice_tests.rs"]
mod component;
#[path = "recipient_graph_learn_tests.rs"]
mod learn;

#[test]
fn resolved_spell_combat_captures_require_schema_121() {
    let (pack, mut message) = battlefield_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    decode_reference_graph(&message.encode_to_vec(), &pack).expect("current combat captures");
    message.graph_schema = 120;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn random_hand_life_origin_requires_schema_119_and_exact_shape() {
    let (pack, mut message) = battlefield_spell_fixture();
    let source = message.stack[0].object;
    let card = message.battlefield[0].handle;
    message.pending = true;
    message.pending_object_choice = Some(proto::PendingObjectChoice {
        cloak_mode_position: None,
        ability_ordinal: None,
        subject: source,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        candidates: vec![source],
        chosen: vec![card],
        inspected: Vec::new(),
        origin: 3,
        connive_occurrence: 0,
        populate_remaining: 0,
        ordered_inspection: Vec::new(),
        explicit_look: false,
        retained_candidates: Vec::new(),
    });
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    assert_eq!(
        graph.pending_object_choice.as_ref().unwrap().origin,
        vizier_magic::SemanticObjectChoiceOrigin::EvaluatedRandomHandLife
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    for mutation in 0..7 {
        let mut invalid = message.clone();
        let choice = invalid.pending_object_choice.as_mut().unwrap();
        match mutation {
            0 => invalid.graph_schema = 118,
            1 => choice.origin = 5,
            2 => choice.chosen.clear(),
            3 => choice.chosen.push(card),
            4 => choice.candidates.clear(),
            5 => choice.candidates[0] = card,
            6 => choice.ordered_inspection.push(card),
            _ => unreachable!(),
        }
        assert!(
            decode_reference_graph(&invalid.encode_to_vec(), &pack).is_err(),
            "{mutation}"
        );
    }
}

#[test]
fn public_entry_counter_history_requires_schema_118_and_bound_selection() {
    let (pack, mut message) = battlefield_spell_fixture();
    let source = message.stack[0].object;
    message.pending = true;
    let mut announcement = message.stack[0].references.clone().unwrap();
    announcement.source = None;
    announcement.paid_cost = None;
    announcement.activated = None;
    announcement.triggered = None;
    message.pending_variables = Some(proto::PendingVariables {
        entry_values: Vec::new(),
        effect_entry: false,
        entry_integers: Vec::new(),
        subject: source,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        variables: vec![proto::VariableBound {
            allowed_values: Vec::new(),
            id: 0,
            minimum: 1,
            maximum: 3,
        }],
        announcement: Some(announcement),
        ability_ordinal: None,
        mana_ability: None,
        cast_face: None,
        prior: vec![proto::PriorObjectGroup {
            source: Some(source),
            decision_player: 1,
            kind: encode_object_group_choice_kind(vizier_magic::ObjectGroupChoiceKind::CostPayment),
            minimum: 1,
            maximum: 1,
            ordered: false,
            candidates: vec![source],
            selected: vec![source],
        }],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    assert_eq!(graph.pending_variables.as_ref().unwrap().prior.len(), 1);
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    for mutation in 0..8 {
        let mut forged = message.clone();
        let variables = forged.pending_variables.as_mut().unwrap();
        match mutation {
            0 => forged.graph_schema = 117,
            1 => variables.prior[0].source = None,
            2 => variables.prior[0].decision_player = 2,
            3 => variables.prior[0].maximum = 2,
            4 => variables.prior[0].selected.push(source),
            5 => variables.prior[0].candidates.clear(),
            6 => variables.subject_kind = 1,
            7 => {
                let duplicate = variables.prior[0].clone();
                variables.prior.push(duplicate);
            }
            _ => unreachable!(),
        }
        assert!(decode_reference_graph(&forged.encode_to_vec(), &pack).is_err());
    }
}

#[test]
fn player_choice_purposes_require_schema_118_and_checked_domains() {
    entry_defender::check_player_choice_purposes();
}

#[test]
fn evaluated_draw_requests_require_schema_116_and_typed_provenance() {
    let (pack, mut message) = reach(|graph| {
        !graph.stack.is_empty()
            && !graph.battlefield.is_empty()
            && !graph.recipient_hand.is_empty()
            && !graph.pending
    });
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    message.pending = true;
    message.pending_discard_placement = Some(proto::PendingDiscardPlacement {
        prior_placements: Vec::new(),
        subject: message.stack[0].object,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        source: message.battlefield[0].handle,
        cards: vec![message.recipient_hand[0].handle],
        prior: Vec::new(),
        random_count: 0,
        evaluation_origin: 2,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    for mutation in 0..5 {
        let mut invalid = message.clone();
        let choice = invalid.pending_discard_placement.as_mut().unwrap();
        match mutation {
            0 => invalid.graph_schema = 115,
            1 => choice.evaluation_origin = 3,
            2 => choice.random_count = 1,
            3 => choice.cards.push(choice.cards[0]),
            4 => choice.evaluation_origin = 0,
            _ => unreachable!(),
        }
        assert!(decode_reference_graph(&invalid.encode_to_vec(), &pack).is_err());
    }
    let group = vizier_magic::SemanticPendingObjectGroup {
        completed_sacrifice_slots: Vec::new(),
        optional_sacrifice_or_damage: false,
        mandatory_payment: false,
        mode_position: None,
        resource_payment: None,
        subject: SemanticPendingSubject::SpecialAction(vizier_magic::SemanticEffectHandle(90)),
        combat_declaration: None,
        command_player: PlayerId(1),
        decision_player: PlayerId(1),
        source: None,
        kind: vizier_magic::ObjectGroupChoiceKind::LibrarySelection,
        minimum: 1,
        maximum: 1,
        ordered: false,
        candidates: vec![AnalysisHandle(21), AnalysisHandle(22)],
        inspected: Vec::new(),
        prior_placements: Vec::new(),
        prior: Vec::new(),
    };
    let encoded = object_group::encode_pending_object_group(&group).unwrap();
    assert_eq!(
        object_group::semantic_pending_object_group(encoded.clone(), &pack).unwrap(),
        group
    );
    let mut invalid = encoded;
    invalid.kind =
        encode_object_group_choice_kind(vizier_magic::ObjectGroupChoiceKind::SacrificePermanents);
    assert!(object_group::semantic_pending_object_group(invalid, &pack).is_err());
    super::super::dungeon::assert_resource_phase_roundtrip(&pack, &group);
}

#[test]
fn public_draw_decline_progress_requires_schema_117() {
    super::dredge::dredge_remaining_draws_round_trip_and_reject_invalid_counts();
    let (pack, mut message) = reach(|graph| !graph.battlefield.is_empty() && !graph.pending);
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    message.pending = true;
    message.pending_draw_replacement = Some(proto::PendingDrawReplacement {
        remaining_draws: None,
        command_player: 1,
        decision_player: 1,
        draw_player: 2,
        options: vec![message.battlefield[0].handle],
        spell: None,
        prior: vec![proto::DrawReplacementAnswer {
            player: 2,
            occurrence: 0,
            source: None,
        }],
        occurrence: 0,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    assert!(
        graph.pending_draw_replacement.unwrap().prior[0]
            .source
            .is_none()
    );
    message.graph_schema = 116;
    assert!(decode_reference_graph(&message.encode_to_vec(), &pack).is_err());
}

#[test]
fn constrained_cleanup_progress_requires_schema_117() {
    let (pack, mut message) = reach(|graph| !graph.battlefield.is_empty() && !graph.pending);
    message.pending = true;
    let source = message.battlefield[0].handle;
    message.pending_constrained_untap = Some(proto::PendingConstrainedUntap {
        command_player: 1,
        decision_player: 1,
        source,
        candidates: vec![source],
        chosen: vec![],
        turn_replacements: vec![],
        prior_cleanup: vec![],
        hidden_cleanup_discard_count: Some(1),
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    assert_eq!(
        graph
            .pending_constrained_untap
            .as_ref()
            .unwrap()
            .hidden_cleanup_discard_count,
        Some(1)
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    message.graph_schema = 116;
    assert!(decode_reference_graph(&message.encode_to_vec(), &pack).is_err());
}

#[test]
fn public_player_topology_requires_schema_115_and_a_complete_roster() {
    let (pack, mut message) = battlefield_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    message.graph_schema = 114;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
    message.graph_schema = SemanticReferenceGraph::SCHEMA_VERSION;
    let mut missing = message.clone();
    missing.topology = None;
    assert!(decode_reference_graph(&missing.encode_to_vec(), &pack).is_err());
    let mut duplicate = message.clone();
    duplicate.topology.as_mut().unwrap().player_ring = vec![1, 1];
    assert_eq!(rejection(&pack, &duplicate), WireErrorKind::InvalidDomain);
    let mut foreign = message.clone();
    foreign.topology.as_mut().unwrap().player_ring[0] = 999;
    assert_eq!(rejection(&pack, &foreign), WireErrorKind::InvalidDomain);
    let mut seats = message.clone();
    seats
        .topology
        .as_mut()
        .unwrap()
        .participants
        .as_mut()
        .unwrap()
        .seats
        .pop();
    assert_eq!(rejection(&pack, &seats), WireErrorKind::InvalidDomain);
    let mut excessive = message;
    excessive.topology.as_mut().unwrap().player_ring =
        vec![1; vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES + 1];
    assert_eq!(
        rejection(&pack, &excessive),
        WireErrorKind::CollectionTooLarge
    );
}

#[test]
fn native_ability_occurrence_sources_require_schema_114() {
    let (pack, mut message) = battlefield_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("current graph");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    message.graph_schema = 113;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn scheduled_public_choices_require_schema_113_and_typed_trigger_captures() {
    let (pack, mut message) = battlefield_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    for land_type in vizier_content_magic::BasicLandType::ALL {
        let mut value = SemanticObjectReferences {
            source_control_epoch: None,
            spell_is_copy: false,
            sneak_defender: None,
            source: None,
            choices: None,
            paid_cost: None,
            activated: None,
            triggered: Some(vizier_magic::SemanticTriggeredAnnouncement {
                is_copy: false,
                cardpack_hash: pack.canonical_hash(),
                definition: vizier_content_magic::AbilityDefId::from_index(0),
                owner: PlayerId(1),
                controller: PlayerId(1),
                color_words: Vec::new(),
                captures: vec![vizier_magic::SemanticTriggerCapture::BasicLandType(
                    land_type,
                )],
            }),
            inherent: None,
            target_groups: Vec::new(),
            ordered: Vec::new(),
        };
        let encoded = super::super::announcements::references(&value).unwrap();
        assert!(matches!(
            encoded.triggered.as_ref().unwrap().captures[0].kind,
            Some(proto::trigger_capture::Kind::BasicLandType(_))
        ));
        assert_eq!(
            super::super::announcements::semantic_references(encoded.clone()).unwrap(),
            value
        );
        let mut invalid = encoded;
        invalid.triggered.as_mut().unwrap().captures[0].kind =
            Some(proto::trigger_capture::Kind::BasicLandType(99));
        assert!(super::super::announcements::semantic_references(invalid).is_err());
        value.triggered.as_mut().unwrap().captures[0] =
            vizier_magic::SemanticTriggerCapture::Integer(1.into());
        assert!(matches!(
            super::super::announcements::references(&value)
                .unwrap()
                .triggered
                .unwrap()
                .captures[0]
                .kind,
            Some(proto::trigger_capture::Kind::Integer(1))
        ));
    }
    message.graph_schema = 112;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn public_exile_permissions_require_schema_112_and_preserve_capture_slots() {
    use vizier_magic::state::{
        Duration, EffectKind, RuleQueryEffect, RuleQueryKind, RuleTag, TypedValue,
    };
    use vizier_magic::{
        SemanticCostSource, SemanticEffectHandle, SemanticEffectState, SemanticObjectReference,
        SemanticTimestamp,
    };
    let (pack, message) = battlefield_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    let mut graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("current graph");
    let object = SemanticObjectReference::Present(graph.battlefield[0].handle);
    graph.effects = [
        (116_005, vec![TypedValue::Object(object)]),
        (
            702_028,
            vec![TypedValue::Bool(true), TypedValue::Object(object)],
        ),
        (
            702_029,
            vec![
                TypedValue::Bool(true),
                TypedValue::Object(object),
                TypedValue::Integer(2.into()),
                TypedValue::Integer(1.into()),
                TypedValue::Integer(6.into()),
                TypedValue::Integer(2.into()),
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (tag, captured))| SemanticEffectState {
        id: SemanticEffectHandle(u64::try_from(index).unwrap() + 1),
        game: (),
        flow: Some(()),
        source: SemanticCostSource::Object(object),
        controller: Some(graph.viewer),
        created_at: SemanticTimestamp(u64::try_from(index).unwrap() + 1),
        duration: Duration::Permanent,
        program: vizier_content_magic::ProgramId::from_index(0),
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: RuleTag(tag),
            predicate: None,
            priority: 0,
        }),
        captured,
    })
    .collect();
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut previous = message;
    previous.graph_schema = 111;
    assert_eq!(
        rejection(&pack, &previous),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn registered_trigger_semantics_require_schema_106() {
    let (pack, message) = battlefield_fixture();
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("current graph");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph,
    );
    let mut previous = message;
    previous.graph_schema = 105;
    assert_eq!(
        rejection(&pack, &previous),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn own_hand_rows_require_canonical_handle_order_in_current_schema() {
    let (pack, mut message) = reach(|graph| graph.recipient_hand.len() >= 2);
    assert!(
        message
            .recipient_hand
            .windows(2)
            .all(|pair| pair[0].handle < pair[1].handle)
    );
    let mut previous = message.clone();
    previous.graph_schema = 86;
    assert_eq!(
        rejection(&pack, &previous),
        WireErrorKind::UnsupportedVersion
    );
    let mut graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("graph");
    graph.recipient_hand.swap(0, 1);
    assert!(matches!(
        encode_reference_graph(&graph),
        Err(WireError {
            kind: WireErrorKind::InvalidDomain,
            ..
        })
    ));
    message.recipient_hand.swap(0, 1);
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

#[test]
fn first_damage_order_round_trips_bound_options() {
    let (pack, mut message) = reach(spell);
    message.pending = true;
    message.pending_damage_order = Some(proto::PendingDamageOrder {
        prior_answers: Vec::new(),
        incoming_spell_damage: None,
        subject: Some(proto::pending_damage_order::Subject::Spell(
            message.stack[0].object,
        )),
        command_player: 1,
        decision_player: 1,
        affected: Some(proto::Target {
            kind: Some(proto::target::Kind::Player(1)),
        }),
        options: vec![
            proto::DamageOrderOption {
                basis: Some(1),
                id: 1,
                kind: 1,
                source: None,
                share: None,
            },
            proto::DamageOrderOption {
                basis: None,
                id: 2,
                kind: 1,
                source: Some(message.stack[0].object),
                share: None,
            },
        ],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("damage order");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = SemanticReferenceGraph::SCHEMA_VERSION - 1;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    let mut resumed = message.clone();
    resumed.pending_damage_order.as_mut().unwrap().prior_answers = vec![1, 2];
    let restored = decode_reference_graph(&resumed.encode_to_vec(), &pack).expect("prior answers");
    assert_eq!(
        restored
            .pending_damage_order
            .as_ref()
            .unwrap()
            .prior_answers,
        [1, 2]
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&restored).expect("encode"), &pack)
            .expect("decode"),
        restored
    );
    resumed.pending_damage_order.as_mut().unwrap().prior_answers[0] = 0;
    assert_eq!(rejection(&pack, &resumed), WireErrorKind::InvalidId);
    let mut bad_mana = message.clone();
    bad_mana.pending_damage_order.as_mut().unwrap().subject = Some(
        proto::pending_damage_order::Subject::ManaActivation(proto::SelectedManaSource {
            source: message.stack[0].object,
            ability_ordinal: 2,
            mana_kind: Some(999),
            sacrifice: None,
            counters_removed: None,
            mana_combination: None,
        }),
    );
    assert_eq!(rejection(&pack, &bad_mana), WireErrorKind::UnknownEnum);
    let mut bad_ability = message.clone();
    bad_ability.pending_damage_order.as_mut().unwrap().subject =
        Some(proto::pending_damage_order::Subject::Ability(0));
    assert_eq!(rejection(&pack, &bad_ability), WireErrorKind::InvalidId);
    let mut bad_basis = message.clone();
    bad_basis.pending_damage_order.as_mut().unwrap().options[0].basis = Some(999);
    assert_eq!(rejection(&pack, &bad_basis), WireErrorKind::UnknownEnum);
    message.pending_damage_order.as_mut().unwrap().options[0].kind = 9;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

#[test]
fn combat_damage_order_round_trips_bound_divisions() {
    let (pack, mut message) = reach(|graph| !graph.pending && !graph.battlefield.is_empty());
    let source = message.battlefield[0].handle;
    let affected = encode_semantic_target(&SemanticReferenceTarget::Object(
        SemanticObjectReference::Present(AnalysisHandle(source)),
    ))
    .expect("bound object target");
    message.pending = true;
    message.pending_damage_order = Some(proto::PendingDamageOrder {
        prior_answers: Vec::new(),
        incoming_spell_damage: None,
        subject: Some(proto::pending_damage_order::Subject::CombatAssignment(
            proto::CombatDamageAssignments {
                divisions: vec![proto::CombatDamageDivision {
                    source,
                    recipient: Some(affected),
                    amount: 2,
                }],
            },
        )),
        command_player: 1,
        decision_player: 2,
        affected: Some(affected),
        options: vec![proto::DamageOrderOption {
            basis: None,
            id: 1,
            kind: 1,
            source: Some(source),
            share: None,
        }],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("combat order");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut step = message.clone();
    step.pending_damage_order.as_mut().expect("order").subject =
        Some(proto::pending_damage_order::Subject::CombatStep(true));
    let step_graph = decode_reference_graph(&step.encode_to_vec(), &pack).expect("combat step");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&step_graph).expect("encode"), &pack)
            .expect("decode"),
        step_graph
    );
    step.pending_damage_order.as_mut().expect("order").subject =
        Some(proto::pending_damage_order::Subject::CombatStep(false));
    assert_eq!(rejection(&pack, &step), WireErrorKind::InvalidDomain);
    let mut old = message.clone();
    old.graph_schema = 60;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    let order = message.pending_damage_order.as_mut().expect("order");
    let Some(proto::pending_damage_order::Subject::CombatAssignment(assignments)) =
        order.subject.as_mut()
    else {
        panic!("combat assignment");
    };
    assignments.divisions[0].amount = -1;
    assert_eq!(rejection(&pack, &message), WireErrorKind::OutOfRange);
}

#[test]
fn cleanup_discard_round_trips_only_distinct_hand_handles() {
    let (pack, mut message) = reach(|graph| !graph.pending && graph.recipient_hand.len() >= 2);
    let candidates = message
        .recipient_hand
        .iter()
        .map(|card| card.handle)
        .collect::<Vec<_>>();
    message.pending = true;
    message.pending_cleanup_discard = Some(proto::PendingCleanupDiscard {
        command_player: 1,
        decision_player: 1,
        count: 1,
        candidates: candidates.clone(),
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("cleanup choice");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 61;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    let mut noncanonical = message.clone();
    noncanonical
        .pending_cleanup_discard
        .as_mut()
        .expect("cleanup")
        .candidates
        .reverse();
    assert_eq!(
        rejection(&pack, &noncanonical),
        WireErrorKind::InvalidDomain
    );
    let cleanup = message.pending_cleanup_discard.as_mut().expect("cleanup");
    cleanup.count = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::OutOfRange);
    let cleanup = message.pending_cleanup_discard.as_mut().expect("cleanup");
    cleanup.count = 1;
    cleanup.candidates[1] = cleanup.candidates[0];
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
    let cleanup = message.pending_cleanup_discard.as_mut().expect("cleanup");
    cleanup.candidates[1] = candidates[1];
    cleanup.candidates[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn balance_discard_placement_round_trips_bound_history() {
    let (pack, mut message) = reach(|graph| {
        !graph.stack.is_empty()
            && !graph.battlefield.is_empty()
            && graph.recipient_hand.len() >= 2
            && !graph.pending
    });
    let spell = message.stack[0].object;
    let source = message.battlefield[0].handle;
    let cards = message
        .recipient_hand
        .iter()
        .take(2)
        .map(|card| card.handle)
        .collect::<Vec<_>>();
    message.pending = true;
    message.pending_discard_placement = Some(proto::PendingDiscardPlacement {
        prior_placements: Vec::new(),
        subject: spell,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        source,
        cards: cards.clone(),
        prior: vec![proto::PriorObjectGroup {
            decision_player: 1,
            source: Some(spell),
            kind: encode_object_group_choice_kind(
                vizier_magic::ObjectGroupChoiceKind::CleanupDiscard,
            ),
            minimum: 2,
            maximum: 2,
            ordered: false,
            candidates: cards.clone(),
            selected: cards.clone(),
        }],
        random_count: 0,
        evaluation_origin: 0,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("placement");
    assert_eq!(
        graph
            .pending_discard_placement
            .as_ref()
            .expect("placement")
            .prior[0]
            .decision_player,
        PlayerId(1)
    );
    let mut missing_subject = message.clone();
    missing_subject
        .pending_discard_placement
        .as_mut()
        .expect("placement")
        .prior[0]
        .decision_player = 0;
    assert!(decode_reference_graph(&missing_subject.encode_to_vec(), &pack).is_err());
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut random = message.clone();
    let placement = random
        .pending_discard_placement
        .as_mut()
        .expect("placement");
    placement.prior.clear();
    placement.random_count = 2;
    let mut invalid_subject = random.clone();
    for tag in [3, u32::MAX] {
        invalid_subject
            .pending_discard_placement
            .as_mut()
            .expect("placement")
            .subject_kind = tag;
        assert!(decode_reference_graph(&invalid_subject.encode_to_vec(), &pack).is_err());
    }
    let random_graph = decode_reference_graph(&random.encode_to_vec(), &pack).expect("random");
    assert_eq!(
        decode_reference_graph(
            &encode_reference_graph(&random_graph).expect("encode"),
            &pack
        )
        .expect("decode"),
        random_graph
    );
    random
        .pending_discard_placement
        .as_mut()
        .expect("placement")
        .random_count = 1;
    assert_eq!(rejection(&pack, &random), WireErrorKind::OutOfRange);
    let mut old = message.clone();
    old.graph_schema = 64;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    let choice = message.pending_discard_placement.as_mut().expect("choice");
    choice.cards[1] = choice.cards[0];
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
    let choice = message.pending_discard_placement.as_mut().expect("choice");
    choice.cards = cards;
    choice.source = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn first_value_choice_round_trips_bound_candidates() {
    let (pack, mut message) = reach(spell);
    message.pending = true;
    message.pending_value_choice = Some(proto::PendingValueChoice {
        called_coin_wins: None,
        counter_choice: None,
        subject: Some(proto::pending_value_choice::Subject::Spell(
            message.stack[0].object,
        )),
        command_player: 1,
        decision_player: 1,
        candidates: vec![crate::wire::decision_value::encode(
            vizier_magic::state::DecisionValue::Bool(false),
        )],
        prior: vec![crate::wire::decision_value::encode(
            vizier_magic::state::DecisionValue::Color(vizier_magic::state::Color::Blue),
        )],
        committed_prefix: true,
        player_iteration: None,
        time_travel: None,
        historical_queries: vec![proto::ScalarQueryObservation {
            instruction: 2,
            player: 1,
            value: -20,
        }],
        counter_adjustments: None,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("value choice");
    assert!(
        graph
            .pending_value_choice
            .as_ref()
            .expect("choice")
            .committed_prefix
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 89;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    for mutation in 0..4 {
        let mut changed = message.clone();
        let observations = &mut changed
            .pending_value_choice
            .as_mut()
            .unwrap()
            .historical_queries;
        match mutation {
            0 => observations[0].player = 0,
            1 => observations.push(observations[0]),
            2 => observations.insert(
                0,
                proto::ScalarQueryObservation {
                    instruction: 3,
                    player: 1,
                    value: 0,
                },
            ),
            3 => {
                *observations = (0..129)
                    .map(|instruction| proto::ScalarQueryObservation {
                        instruction,
                        player: 1,
                        value: 0,
                    })
                    .collect();
            }
            _ => unreachable!(),
        }
        assert_eq!(
            rejection(&pack, &changed),
            if mutation == 0 {
                WireErrorKind::InvalidId
            } else {
                WireErrorKind::InvalidDomain
            }
        );
    }
    let choice = message.pending_value_choice.as_mut().expect("choice");
    choice.subject = Some(proto::pending_value_choice::Subject::Spell(0));
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    let choice = message.pending_value_choice.as_mut().expect("choice");
    choice.subject = Some(proto::pending_value_choice::Subject::Ability(
        message.stack[0].object,
    ));
    let ability_graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("ability");
    assert!(matches!(
        ability_graph.pending_value_choice.expect("choice").subject,
        vizier_magic::SemanticValueChoiceSubject::Ability(_)
    ));
    let choice = message.pending_value_choice.as_mut().expect("choice");
    choice.candidates.clear();
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
    let choice = message.pending_value_choice.as_mut().expect("choice");
    choice.candidates.push(crate::wire::decision_value::encode(
        vizier_magic::state::DecisionValue::Bool(false),
    ));
    choice.prior = vec![choice.prior[0]; 33];
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

#[test]
fn first_draw_replacement_round_trips_public_sources() {
    let (pack, mut message) = reach(|graph| !graph.pending && !graph.battlefield.is_empty());
    let source = message.battlefield[0].handle;
    message.pending = true;
    message.pending_draw_replacement = Some(proto::PendingDrawReplacement {
        remaining_draws: None,
        command_player: 1,
        decision_player: 1,
        draw_player: 1,
        options: vec![source],
        spell: None,
        prior: Vec::new(),
        occurrence: 0,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("draw replacement");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 59;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    old.graph_schema = 66;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    old.graph_schema = 67;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    old.graph_schema = 68;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message.pending_draw_replacement.as_mut().unwrap().options[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    message.pending_draw_replacement.as_mut().unwrap().options[0] = source;
    message.pending_draw_replacement.as_mut().unwrap().spell = Some(0);
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);

    let (pack, mut spell_message) = reach(|graph| spell(graph) && !graph.battlefield.is_empty());
    let spell = spell_message
        .stack
        .iter()
        .find(|entry| entry.spell.is_some())
        .expect("spell row")
        .object;
    spell_message.pending = true;
    spell_message.pending_draw_replacement = Some(proto::PendingDrawReplacement {
        remaining_draws: None,
        command_player: 1,
        decision_player: 1,
        draw_player: 1,
        options: vec![spell_message.battlefield[0].handle],
        spell: Some(spell),
        prior: Vec::new(),
        occurrence: 0,
    });
    let graph = decode_reference_graph(&spell_message.encode_to_vec(), &pack).expect("spell draw");
    assert_eq!(
        graph
            .pending_draw_replacement
            .as_ref()
            .unwrap()
            .stack_object,
        Some(AnalysisHandle(spell))
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let pending = spell_message.pending_draw_replacement.as_mut().unwrap();
    pending.prior.push(proto::DrawReplacementAnswer {
        player: 1,
        occurrence: 0,
        source: None,
    });
    pending.occurrence = 1;
    let graph =
        decode_reference_graph(&spell_message.encode_to_vec(), &pack).expect("prior answer");
    assert_eq!(
        graph.pending_draw_replacement.as_ref().unwrap().prior.len(),
        1
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    spell_message
        .pending_draw_replacement
        .as_mut()
        .unwrap()
        .prior[0]
        .source = Some(0);
    assert_eq!(rejection(&pack, &spell_message), WireErrorKind::InvalidId);
    spell_message
        .pending_draw_replacement
        .as_mut()
        .unwrap()
        .prior = vec![
        proto::DrawReplacementAnswer {
            player: 1,
            occurrence: 0,
            source: None,
        };
        65
    ];
    assert_eq!(rejection(&pack, &spell_message), WireErrorKind::OutOfRange);
}

#[test]
fn temporary_revealed_draws_round_trip_without_hidden_neighbors() {
    let (pack, mut message) = reach(|graph| !graph.pending && !graph.recipient_hand.is_empty());
    let hand_handle = message.recipient_hand[0].handle;
    let definition = message.recipient_hand[0].definition;
    message.pending = true;
    message.revealed_draw = Some(proto::RevealedDrawCard {
        handle: hand_handle + 100_000,
        definition,
        owner: message.viewer,
        depth: 0,
        perpetual: Vec::new(),
    });
    message.prior_revealed_draws = vec![proto::RevealedDrawCard {
        handle: hand_handle + 100_001,
        definition,
        owner: message.viewer,
        depth: 1,
        perpetual: Vec::new(),
    }];
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("revealed draw");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut prior_only = message.clone();
    prior_only.revealed_draw = None;
    let graph = decode_reference_graph(&prior_only.encode_to_vec(), &pack)
        .expect("earlier reveal without a current card");
    assert!(graph.revealed_draw.is_none());
    assert_eq!(graph.prior_revealed_draws.len(), 1);
    let mut old = message.clone();
    old.graph_schema = 70;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message.revealed_draw.as_mut().unwrap().handle = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    message.revealed_draw.as_mut().unwrap().handle = hand_handle + 100_000;
    message.revealed_draw.as_mut().unwrap().definition = u32::MAX;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::InvalidContentReference
    );
    message.revealed_draw.as_mut().unwrap().definition = definition;
    message.prior_revealed_draws[0].handle = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn positioned_library_card_round_trips_without_hidden_neighbors() {
    let (pack, mut message) = reach(|graph| !graph.recipient_hand.is_empty());
    let hand = &message.recipient_hand[0];
    message.visible_library = vec![proto::RevealedDrawCard {
        handle: hand.handle + 300_000,
        definition: hand.definition,
        owner: message.viewer,
        depth: 0,
        perpetual: Vec::new(),
    }];
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("known library");
    assert_eq!(graph.visible_library.len(), 1);
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 71;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message.visible_library[0].handle = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn recipient_outside_inventory_round_trips_without_opponent_cards() {
    let (pack, mut message) = reach(|graph| !graph.recipient_hand.is_empty());
    let definition = message.recipient_hand[0].definition;
    message
        .players
        .iter_mut()
        .find(|player| player.id == message.viewer)
        .expect("recipient")
        .outside_game = 2;
    message.recipient_outside_game = vec![definition; 2];
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("own inventory");
    assert_eq!(graph.recipient_outside_game.len(), 2);
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 72;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    let mut wrong_count = message.clone();
    wrong_count.recipient_outside_game.pop();
    assert_eq!(rejection(&pack, &wrong_count), WireErrorKind::InvalidDomain);
    message.recipient_outside_game[0] = u32::MAX;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::InvalidContentReference
    );
}

#[test]
fn component_choice_round_trips_definitions_without_component_ids() {
    component::assert_round_trips();
}

#[test]
fn visible_other_hand_round_trips_without_hidden_neighbors() {
    let (pack, mut message) = reach(|graph| !graph.recipient_hand.is_empty());
    let definition = message.recipient_hand[0].definition;
    message.visible_other_hands = vec![proto::VisibleOtherHandCard {
        handle: message.recipient_hand[0].handle + 200_000,
        definition,
        owner: if message.viewer == 1 { 2 } else { 1 },
        perpetual: Vec::new(),
    }];
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("visible hand");
    assert_eq!(graph.visible_other_hands.len(), 1);
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 70;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message.visible_other_hands[0].handle = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    message.visible_other_hands[0].handle = message.recipient_hand[0].handle + 200_000;
    message.visible_other_hands[0].definition = u32::MAX;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::InvalidContentReference
    );
}

#[test]
fn resolving_reference_round_trips_live_and_retained_handles() {
    let (pack, mut message) = reach(spell);
    let handle = AnalysisHandle(message.stack[0].object);
    message.resolving = Some(encode_reference(
        &ids::reference(&SemanticObjectReference::Present(handle)).expect("live reference"),
    ));
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("resolving spell");
    assert_eq!(
        graph.resolving,
        Some(vizier_magic::SemanticResolvingReference::Object(
            SemanticObjectReference::Present(handle)
        ))
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 54;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);

    let (pack, mut message) = reach(|graph| !graph.snapshots.is_empty());
    let snapshot = SemanticSnapshotHandle(message.snapshots[0].handle);
    message.resolving = Some(encode_reference(
        &ids::reference(&SemanticObjectReference::Snapshot(snapshot)).expect("retained reference"),
    ));
    let graph =
        decode_reference_graph(&message.encode_to_vec(), &pack).expect("retained resolving");
    assert_eq!(
        graph.resolving,
        Some(vizier_magic::SemanticResolvingReference::Object(
            SemanticObjectReference::Snapshot(snapshot)
        ))
    );
}

#[test]
fn recipient_hand_requires_valid_card_and_handle() {
    let (pack, message) = reach(|graph| !graph.recipient_hand.is_empty());
    let mut invalid_handle = message.clone();
    invalid_handle.recipient_hand[0].handle = 0;
    assert_eq!(rejection(&pack, &invalid_handle), WireErrorKind::InvalidId);

    let mut invalid_card = message.clone();
    invalid_card.recipient_hand[0].definition = u32::MAX;
    assert_eq!(
        rejection(&pack, &invalid_card),
        WireErrorKind::InvalidContentReference
    );

    let mut old_schema = message;
    old_schema.graph_schema = 27;
    assert_eq!(
        rejection(&pack, &old_schema),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn graph_decoding_rejects_identities_no_graph_produces() {
    use proto::target::Kind;
    use vizier_protocol::vizier::mtg::v2::object_reference::Kind as Reference;
    let (pack, message) = reach(spell);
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

/// Random play never kept a stored relation or a resolved ability's
/// snapshot, so these rows join a real graph to cover their identities.
#[test]
fn relations_and_ability_snapshots_round_trip() {
    use vizier_magic::state::{Duration, RelationEndpoint, RelationKind, RelationSnapshot};
    use vizier_magic::{
        SemanticAbilityHandle, SemanticAbilitySnapshot, SemanticCostSource,
        SemanticObjectReference, SemanticRelation, SemanticSnapshotHandle, SemanticTimestamp,
    };
    let (pack, message) = reach(|graph| spell(graph) && !graph.battlefield.is_empty());
    let mut graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("graph");
    let present = SemanticObjectReference::Present(graph.battlefield[0].handle);
    let retained = SemanticObjectReference::Snapshot(SemanticSnapshotHandle(3));
    graph.battlefield[0].relations.push(RelationSnapshot {
        kind: RelationKind::Attachment,
        from: RelationEndpoint::Object(present),
        to: RelationEndpoint::Object(retained),
    });
    graph.relations = vec![
        SemanticRelation {
            kind: RelationKind::Attachment,
            from: RelationEndpoint::Object(present),
            to: RelationEndpoint::Object(retained),
            source: SemanticCostSource::Ability(SemanticAbilityHandle(5)),
            created_at: SemanticTimestamp(4),
            duration: Duration::Permanent,
        },
        SemanticRelation {
            kind: RelationKind::Creator,
            from: RelationEndpoint::Player(PlayerId(2)),
            to: RelationEndpoint::Object(present),
            source: SemanticCostSource::Object(retained),
            created_at: SemanticTimestamp(6),
            duration: Duration::Permanent,
        },
    ];
    graph.ability_snapshots.push(SemanticAbilitySnapshot {
        handle: SemanticAbilityHandle(9),
        references: graph.stack[0].references.clone(),
    });
    let bytes = encode_reference_graph(&graph).expect("encode");
    assert_eq!(
        decode_reference_graph(&bytes, &pack).expect("decode"),
        graph
    );
}

#[test]
fn recorded_public_object_costs_require_schema_108() {
    let (pack, mut message) = battlefield_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    decode_reference_graph(&message.encode_to_vec(), &pack).expect("current cost semantics");
    message.graph_schema = 107;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn evaluated_library_inspections_require_schema_109() {
    let (pack, mut message) = battlefield_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    decode_reference_graph(&message.encode_to_vec(), &pack).expect("current library semantics");
    message.graph_schema = 108;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}

#[test]
fn legend_rule_continuations_require_schema_110() {
    let (pack, mut message) = reach(|graph| graph.battlefield.len() >= 3);
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    message.pending = true;
    message.decision_control = Some(proto::DecisionControl {
        subject: message.viewer,
        authority: message.viewer,
    });
    message.pending_legend_rule = Some(proto::PendingLegendRule {
        chosen: vec![message.battlefield[2].handle],
        prior_protections: Vec::new(),
        command_player: message.viewer,
        decision_player: message.viewer,
        candidates: message
            .battlefield
            .iter()
            .take(2)
            .map(|row| row.handle)
            .collect(),
    });
    assert_eq!(
        message
            .pending_legend_rule
            .as_ref()
            .unwrap()
            .candidates
            .len(),
        2
    );
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("legend graph");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut previous = message.clone();
    previous.graph_schema = 109;
    assert_eq!(
        rejection(&pack, &previous),
        WireErrorKind::UnsupportedVersion
    );
    for mutation in 0..8 {
        let mut forged = message.clone();
        let choice = forged.pending_legend_rule.as_mut().unwrap();
        match mutation {
            0 => {
                choice.candidates.pop();
            }
            1 => choice.candidates[1] = choice.candidates[0],
            2 => choice.candidates[0] = 0,
            3 => choice.decision_player = 0,
            4 => choice.chosen[0] = 0,
            5 => choice.chosen.push(choice.chosen[0]),
            6 => choice.chosen[0] = choice.candidates[0],
            7 => choice.chosen[0] = u64::MAX,
            _ => unreachable!(),
        }
        assert!(
            decode_reference_graph(&forged.encode_to_vec(), &pack).is_err(),
            "wire forgery {mutation}"
        );
    }
}

#[test]
fn combat_land_groups_require_schema_111_and_exact_declaration_tags() {
    let (pack, mut message) = battlefield_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    let candidate = message.battlefield[0].handle;
    message.pending = true;
    message.decision_control = Some(proto::DecisionControl {
        subject: message.viewer,
        authority: message.viewer,
    });
    message.pending_object_group = Some(proto::PendingObjectGroup {
        completed_sacrifice_slots: Vec::new(),
        prior_placements: Vec::new(),
        subject: 0,
        subject_kind: 8,
        command_player: message.viewer,
        decision_player: message.viewer,
        kind: encode_object_group_choice_kind(crate::ObjectGroupChoiceKind::SacrificePermanents),
        minimum: 1,
        maximum: 1,
        candidates: vec![candidate],
        combat_declaration: Some(proto::PendingCombatDeclaration {
            declaration: Some(proto::pending_combat_declaration::Declaration::Attack(
                proto::PendingAttackDeclaration {
                    attacker_defenders: Vec::new(),
                    attackers: vec![candidate],
                    defender: 2,
                    bands: vec![],
                },
            )),
        }),
        ..Default::default()
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("combat land graph");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph,
    );
    let mut previous = message.clone();
    previous.graph_schema = 110;
    assert_eq!(
        rejection(&pack, &previous),
        WireErrorKind::UnsupportedVersion
    );
    for mutation in 0..4 {
        let mut forged = message.clone();
        let choice = forged.pending_object_group.as_mut().unwrap();
        match mutation {
            0 => choice.combat_declaration = None,
            1 => choice.subject = candidate,
            2 => {
                choice.subject = candidate;
                choice.subject_kind = 3;
            }
            3 => choice.combat_declaration.as_mut().unwrap().declaration = None,
            _ => unreachable!(),
        }
        assert!(
            decode_reference_graph(&forged.encode_to_vec(), &pack).is_err(),
            "wire forgery {mutation}"
        );
    }
    let mut forged = graph;
    forged.pending_object_group.as_mut().unwrap().subject =
        SemanticPendingSubject::ResolutionAbility(AnalysisHandle(candidate));
    assert!(encode_reference_graph(&forged).is_err());
}

#[path = "recipient_graph_entry_defender_tests.rs"]
mod entry_defender;
