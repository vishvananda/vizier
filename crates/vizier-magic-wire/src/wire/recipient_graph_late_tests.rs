use super::*;

#[test]
fn connive_occurrences_require_schema_125_and_bounded_origin() {
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    message.pending_object_choice = Some(proto::PendingObjectChoice {
        subject: message.stack[0].object,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        candidates: vec![message.battlefield[0].handle],
        origin: 4,
        connive_occurrence: 1,
        ..Default::default()
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("connive choice");
    assert_eq!(
        graph.pending_object_choice.as_ref().unwrap().origin,
        vizier_magic::SemanticObjectChoiceOrigin::EvaluatedConnive { occurrence: 1 }
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    for mutation in 0..4 {
        let mut invalid = message.clone();
        let choice = invalid.pending_object_choice.as_mut().unwrap();
        match mutation {
            0 => invalid.graph_schema = 124,
            1 => choice.connive_occurrence = u32::MAX,
            2 => choice.origin = 2,
            3 => choice.origin = 99,
            _ => unreachable!(),
        }
        assert_eq!(
            rejection(&pack, &invalid),
            if mutation == 0 {
                WireErrorKind::UnsupportedVersion
            } else if mutation == 2 {
                WireErrorKind::InvalidId
            } else {
                WireErrorKind::InvalidDomain
            },
            "mutation {mutation}"
        );
    }
    let mut invalid = graph;
    invalid.pending_object_choice.as_mut().unwrap().origin =
        vizier_magic::SemanticObjectChoiceOrigin::EvaluatedConnive {
            occurrence: u32::MAX,
        };
    assert!(encode_reference_graph(&invalid).is_err());
}

#[test]
fn trigger_order_queue_requires_schema_49_and_trigger_payloads() {
    let (pack, mut message) = reach(|graph| !graph.battlefield.is_empty());
    message.pending = true;
    let source = encode_reference(
        &ids::reference(&SemanticObjectReference::Present(AnalysisHandle(
            message.battlefield[0].handle,
        )))
        .expect("source"),
    );
    let queued = proto::References {
        source: Some(source),
        triggered: Some(proto::Triggered {
            is_copy: false,
            cardpack_hash: pack.canonical_hash().0.to_vec(),
            definition: 1,
            owner: 1,
            controller: 1,
            color_words: Vec::new(),
            captures: Vec::new(),
        }),
        ..Default::default()
    };
    message.pending_trigger_order = Some(proto::PendingTriggerOrder {
        command_player: 1,
        decision_player: 1,
        queued: vec![queued.clone(), queued],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("trigger queue");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 48;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_trigger_order
        .as_mut()
        .expect("order")
        .queued[0]
        .triggered = None;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
    let entry = &mut message
        .pending_trigger_order
        .as_mut()
        .expect("order")
        .queued[0];
    entry.triggered = Some(proto::Triggered {
        is_copy: false,
        cardpack_hash: pack.canonical_hash().0.to_vec(),
        definition: 1,
        owner: 1,
        controller: 1,
        color_words: Vec::new(),
        captures: Vec::new(),
    });
    entry.choices = Some(proto::Choices::default());
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn optional_untap_requires_schema_50_and_bound_handles() {
    let (pack, mut message) = reach(|graph| !graph.battlefield.is_empty());
    message.pending = true;
    let target = message.battlefield[0].handle;
    message.pending_optional_untap = Some(proto::PendingOptionalUntap {
        command_player: 1,
        decision_player: 1,
        target,
        constrained_choices: vec![],
        remaining: vec![target],
        kept_tapped: vec![],
        turn_replacements: vec![proto::PriorTurnReplacement {
            selected_source: Some(target),
        }],
        prior_cleanup: vec![],
        hidden_cleanup_discard_count: None,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("optional untap");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 49;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_optional_untap
        .as_mut()
        .expect("choice")
        .remaining[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn constrained_untap_requires_schema_51_and_bound_handles() {
    let (pack, mut message) = reach(|graph| !graph.battlefield.is_empty());
    message.pending = true;
    let source = message.battlefield[0].handle;
    message.pending_constrained_untap = Some(proto::PendingConstrainedUntap {
        command_player: 1,
        decision_player: 1,
        source,
        candidates: vec![source],
        chosen: vec![],
        turn_replacements: vec![proto::PriorTurnReplacement {
            selected_source: Some(source),
        }],
        prior_cleanup: vec![],
        hidden_cleanup_discard_count: None,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("constrained untap");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 50;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_constrained_untap
        .as_mut()
        .expect("choice")
        .candidates[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn turn_replacement_requires_current_schema_and_bound_options() {
    let (pack, mut message) = reach(|graph| !graph.battlefield.is_empty());
    message.pending = true;
    let source = message.battlefield[0].handle;
    message.pending_turn_replacement = Some(proto::PendingTurnReplacement {
        command_player: 1,
        decision_player: 1,
        options: vec![source],
        turn_replacements: Vec::new(),
        prior_cleanup: Vec::new(),
        hidden_cleanup_discard_count: Some(1),
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("turn replacement");
    assert_eq!(
        graph
            .pending_turn_replacement
            .as_ref()
            .unwrap()
            .hidden_cleanup_discard_count,
        Some(1),
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema -= 1;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_turn_replacement
        .as_mut()
        .expect("choice")
        .options[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn opening_bottom_round_trips_only_nonzero_hand_handles() {
    let (pack, mut message) = reach(|graph| !graph.recipient_hand.is_empty());
    message.pending = true;
    let handle = message.recipient_hand[0].handle;
    message.pending_opening_bottom = Some(proto::PendingOpeningBottom {
        begins_on_battlefield: false,
        command_player: 1,
        decision_player: 1,
        count: 1,
        candidates: vec![handle],
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("bottom choice");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 52;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_opening_bottom
        .as_mut()
        .expect("choice")
        .candidates[0] = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}

#[test]
fn coin_flip_round_trips_public_stake_without_rng() {
    let (pack, mut message) = reach(spell);
    message.pending = true;
    let spell = message.stack[0].object;
    message.pending_coin_flip = Some(proto::PendingCoinFlip {
        spell,
        command_player: 1,
        decision_player: 1,
        controller: 1,
        target: 2,
        stake: 4,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("coin flip");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 54;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message.pending_coin_flip.as_mut().expect("choice").spell = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidId);
}
