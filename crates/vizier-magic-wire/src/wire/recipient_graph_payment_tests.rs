//! Payment-subject codec cases share the public graph test fixture.
use super::*;

#[test]
fn drawn_card_life_queue_requires_schema_123_and_bounded_distinct_hand_handles() {
    let (pack, mut message) = spell_fixture();
    message.pending = true;
    message.pending_payment = Some(proto::PendingPayment {
        assist: None,
        instruction_payment: false,
        mode_position: None,
        subject: message.stack[0].object,
        subject_kind: 3,
        command_player: 1,
        decision_player: 1,
        announcement: Some(proto::References {
            choices: Some(proto::Choices::default()),
            ..Default::default()
        }),
        drawn_card_life_queue: vec![17, 16],
        ..Default::default()
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    assert_eq!(
        graph
            .pending_payment
            .as_ref()
            .unwrap()
            .drawn_card_life_queue,
        [AnalysisHandle(17), AnalysisHandle(16)]
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 122;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    for (cards, expected) in [
        (vec![0], WireErrorKind::InvalidId),
        (vec![17, 17], WireErrorKind::InvalidDomain),
        (
            vec![17; vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES + 1],
            WireErrorKind::OutOfRange,
        ),
    ] {
        let mut invalid = message.clone();
        invalid
            .pending_payment
            .as_mut()
            .unwrap()
            .drawn_card_life_queue = cards;
        assert_eq!(rejection(&pack, &invalid), expected);
    }
    for subject_kind in [1, 2, 4, 7, 8, 9] {
        let mut invalid = message.clone();
        let payment = invalid.pending_payment.as_mut().unwrap();
        payment.subject_kind = subject_kind;
        if subject_kind == 4 {
            payment.ability_ordinal = Some(0);
        }
        if subject_kind == 8 {
            payment.subject = 0;
        }
        assert_eq!(rejection(&pack, &invalid), WireErrorKind::InvalidDomain);
    }
    let mut invalid = graph;
    invalid
        .pending_payment
        .as_mut()
        .unwrap()
        .drawn_card_life_queue = vec![AnalysisHandle(17); 2];
    assert_eq!(
        encode_reference_graph(&invalid).unwrap_err().kind,
        WireErrorKind::InvalidDomain
    );
}

#[test]
fn counter_payment_occurrence_round_trips_only_for_a_resolving_spell() {
    let message = proto::PendingPayment {
        subject: 1,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        announcement: Some(proto::References {
            choices: Some(proto::Choices::default()),
            ..Default::default()
        }),
        mode_position: Some(2),
        ..Default::default()
    };
    // A resolving spell or a resolving ability can be at one of its modes
    // (rule 700.2).
    for kind in [2, 3] {
        let mut message = message.clone();
        message.subject_kind = kind;
        let decoded = semantic_pending_payment(message).unwrap();
        assert_eq!(decoded.mode_position, Some(2));
        let round_trip = encode_pending_payment(&decoded).unwrap().encode_to_vec();
        assert_eq!(
            semantic_pending_payment(proto::PendingPayment::decode(round_trip.as_slice()).unwrap())
                .unwrap(),
            decoded
        );
    }
    for position in [0, 65] {
        let mut invalid = message.clone();
        invalid.mode_position = Some(position);
        assert_eq!(
            semantic_pending_payment(invalid).unwrap_err().kind,
            WireErrorKind::OutOfRange
        );
    }
    for (kind, instruction_payment) in [(1, false), (9, false), (2, true), (3, true)] {
        let mut invalid = message.clone();
        invalid.subject_kind = kind;
        invalid.instruction_payment = instruction_payment;
        assert_eq!(
            semantic_pending_payment(invalid).unwrap_err().kind,
            WireErrorKind::InvalidDomain
        );
    }
}

pub(super) fn round_trips_announcement() {
    let (pack, mut message) = reach(spell);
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
        selected_sources: Vec::new(),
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
    // Wire coverage keeps an effect subject distinct from an object subject.
    // Root reconstruction independently proves the live native permission.
    let mut special = message.clone();
    special.pending_payment.as_mut().unwrap().subject_kind = 7;
    let graph = decode_reference_graph(&special.encode_to_vec(), &pack).expect("effect payment");
    assert_eq!(
        graph.pending_payment.as_ref().unwrap().subject,
        SemanticPendingSubject::SpecialAction(vizier_magic::SemanticEffectHandle(
            special.pending_payment.as_ref().unwrap().subject
        ))
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    special.pending_payment.as_mut().unwrap().ability_ordinal = Some(0);
    assert_eq!(rejection(&pack, &special), WireErrorKind::InvalidDomain);
    special.pending_payment.as_mut().unwrap().ability_ordinal = None;
    special.pending_payment.as_mut().unwrap().subject_kind = 999;
    assert_eq!(rejection(&pack, &special), WireErrorKind::InvalidDomain);
    special.pending_payment.as_mut().unwrap().subject_kind = 7;
    special.pending_payment.as_mut().unwrap().subject = 0;
    assert_eq!(rejection(&pack, &special), WireErrorKind::InvalidId);
    let mut selected = message.clone();
    selected
        .pending_payment
        .as_mut()
        .expect("payment")
        .selected_special_sources = vec![1, 1];
    let selected_graph =
        decode_reference_graph(&selected.encode_to_vec(), &pack).expect("special mana");
    assert_eq!(
        selected_graph
            .pending_payment
            .as_ref()
            .expect("payment")
            .selected_special_sources,
        [
            vizier_magic::SemanticEffectHandle(1),
            vizier_magic::SemanticEffectHandle(1),
        ]
    );
    assert_eq!(
        decode_reference_graph(
            &encode_reference_graph(&selected_graph).expect("encode special mana"),
            &pack,
        )
        .expect("decode special mana"),
        selected_graph
    );
    selected.graph_schema = 55;
    assert_eq!(
        rejection(&pack, &selected),
        WireErrorKind::UnsupportedVersion
    );
    selected.graph_schema = SemanticReferenceGraph::SCHEMA_VERSION;
    selected
        .pending_payment
        .as_mut()
        .expect("payment")
        .selected_special_sources[0] = 0;
    assert_eq!(rejection(&pack, &selected), WireErrorKind::InvalidId);
    let mut floating = message.clone();
    floating.pending_payment.as_mut().unwrap().selected_floating = vec![0, 0];
    let floating_graph =
        decode_reference_graph(&floating.encode_to_vec(), &pack).expect("floating");
    assert_eq!(
        floating_graph
            .pending_payment
            .as_ref()
            .unwrap()
            .selected_floating,
        [0, 0]
    );
    assert_eq!(
        decode_reference_graph(
            &encode_reference_graph(&floating_graph).expect("encode floating"),
            &pack
        )
        .expect("decode floating"),
        floating_graph
    );
    floating.graph_schema = 56;
    assert_eq!(
        rejection(&pack, &floating),
        WireErrorKind::UnsupportedVersion
    );
    let mut legacy = message.clone();
    legacy.graph_schema = 33;
    assert_eq!(rejection(&pack, &legacy), WireErrorKind::UnsupportedVersion);
    message
        .pending_payment
        .as_mut()
        .expect("payment")
        .announcement = None;
    assert_eq!(rejection(&pack, &message), WireErrorKind::MissingField);
}
