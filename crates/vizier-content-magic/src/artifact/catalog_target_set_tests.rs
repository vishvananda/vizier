use super::*;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, ProgramKind,
    ProposalKind, QueryKind, SelectorKind, ValueType,
};

#[test]
fn permanent_selection_scope_fields_round_trip() {
    for controller in [None, Some(crate::TriggerPlayer::ActivePlayer)] {
        for creator in [
            None,
            Some(crate::ResolutionObjectDefinition::Source),
            Some(crate::ResolutionObjectDefinition::TargetGroup(7)),
        ] {
            let payment = crate::ResolutionPaymentDefinition {
                cost: crate::ResolutionPaymentCost::PerSelectedPermanent {
                    cost: crate::CostExprId::from_index(0),
                    selection: crate::ResolutionPermanentSelectionDefinition {
                        card_types: vec![crate::CardTypeId::from_index(0)],
                        required_subtypes: Vec::new(),
                        color: Some(crate::ManaColor::Blue),
                        tapped: Some(true),
                        excluded_keywords: Vec::new(),
                        controller,
                        creator,
                        object: None,
                    },
                },
                payer: crate::TriggerPlayer::ActivePlayer,
                effect_on: crate::ResolutionPaymentOutcome::Paid,
                preparation_program: None,
                alternate_program: None,
            };
            let mut encoder = Encoder::default();
            encode_resolution_payment(&mut encoder, Some(&payment)).expect("encode selection");
            let bytes = encoder.finish();
            let mut decoder = Decoder::new(&bytes).expect("decoder");
            assert_eq!(
                decode_resolution_payment(&mut decoder).expect("decode selection"),
                Some(payment)
            );
            decoder.finish().expect("complete selection");
            for length in 0..bytes.len() {
                if let Ok(mut decoder) = Decoder::new(&bytes[..length]) {
                    assert!(decode_resolution_payment(&mut decoder).is_err());
                }
            }
        }
    }
}

#[test]
fn resolution_payment_requires_selected_permanent_bounds() {
    let payment = crate::ResolutionPaymentDefinition {
        cost: crate::ResolutionPaymentCost::MoveSelectedPermanents {
            destination: crate::AbilityZone::Graveyard,
            selection: crate::ResolutionPermanentSelectionDefinition {
                card_types: vec![crate::CardTypeId::from_index(0)],
                required_subtypes: Vec::new(),
                color: None,
                tapped: None,
                excluded_keywords: Vec::new(),
                controller: None,
                creator: None,
                object: None,
            },
            quantity_variable: 3,
            minimum: 2,
            maximum: 4,
            exact_source_counter: None,
            mandatory: false,
        },
        payer: crate::TriggerPlayer::ActivePlayer,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        preparation_program: None,
        alternate_program: None,
    };
    let mut encoder = Encoder::default();
    encode_resolution_payment(&mut encoder, Some(&payment)).unwrap();
    let mut bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        decode_resolution_payment(&mut decoder).unwrap(),
        Some(payment)
    );
    decoder.finish().unwrap();

    let end = bytes.len() - 4; // Payer, outcome, and two absent program IDs.
    assert_eq!(&bytes[end - 4..end], &[2, 0, 4, 0]);
    bytes.drain(end - 4..end);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert!(decode_resolution_payment(&mut decoder).is_err());
}

#[test]
fn creator_provenance_selector_program_round_trips() {
    for selector in [
        SelectorKind::ObjectsInSetCreatedByObject,
        SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
    ] {
        round_trip_object_relationship_selector(selector);
    }
}

fn round_trip_object_relationship_selector(selector: SelectorKind) {
    let objects = Register::new(0, ValueType::ObjectSet);
    let creator = Register::new(1, ValueType::Object);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects, creator],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::Select {
                out: Register::new(2, ValueType::ObjectSet),
                selector,
                inputs: vec![objects, creator],
                maximum: 1024,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encode provenance selector");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decode selector"),
        program
    );
    decoder.finish().expect("complete program");
    for length in 0..bytes.len() {
        if let Ok(mut decoder) = Decoder::new(&bytes[..length]) {
            assert!(decode_program(&mut decoder).is_err());
        }
    }
}

#[test]
fn object_set_size_program_round_trips() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::Query {
                out: Register::new(1, ValueType::Int),
                kind: QueryKind::ObjectSetSize,
                inputs: vec![objects],
            },
            Operation::Return,
        ],
    };
    assert_eq!(query_kind_tag(QueryKind::ObjectSetSize), 36);
    assert_eq!(
        decode_query_kind(36).expect("stable query tag"),
        QueryKind::ObjectSetSize
    );
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encode cardinality program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("cardinality decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decode cardinality program"),
        program
    );
    decoder.finish().expect("complete cardinality program");
}

#[test]
fn selected_target_group_ordered_move_program_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let group = Register::new(2, ValueType::Int);
    let targets = Register::new(3, ValueType::TargetSet);
    let destination = Register::new(4, ValueType::Region);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, ability, destination],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MoveTargetsToRegionInChosenOrder),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: group,
                value: 2,
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, group],
                maximum: 8,
            },
            Operation::ApplyAction {
                kind: ActionKind::MoveTargetsToRegionInChosenOrder,
                inputs: vec![player, targets, destination],
                continuation_slot: Some(0),
                item_bound: 8,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encode ordered target-group move");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("ordered target-group move decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decode ordered target-group move"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn selected_target_set_program_round_trips() {
    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let count = Register::new(2, ValueType::Int);
    let target = Register::new(3, ValueType::Target);
    let amount = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: 4,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::TargetSetSize,
                inputs: vec![targets],
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: 4,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![target, amount],
                }],
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded selected-target program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("selected-target program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded selected-target program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn related_object_selection_program_round_trips() {
    let subject = Register::new(0, ValueType::Object);
    let relation = Register::new(1, ValueType::Int);
    let related = Register::new(2, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::ConstInt {
                out: relation,
                value: 1,
            },
            Operation::Select {
                out: related,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![subject, relation],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encode related-object selection");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("related-object selection decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decode related-object selection"),
        program
    );
    decoder.finish().expect("complete program");
}
