use vizier_content_magic::{AbilityDefId, ProgramId};
use vizier_core::{CheckedI64, EntityId, ObjectId, PlayerId};

use super::*;

#[test]
fn counter_duration_wire_validates_counter_and_object_tags() {
    // The first tag no counter kind owns. A literal here went stale with each new
    // counter kind: Saga's Lore took 39 and the batch read the test as a wire change.
    let unused = vizier_rules::CounterKind::ALL
        .iter()
        .map(|kind| u32::from(kind.tag()))
        .max()
        .expect("counter kinds")
        + 1;
    for (object, counter, valid) in [
        (1, 35, true),
        (2, 13, true),
        (1, 0, false),
        (1, 36, true),
        (1, 37, true),
        (1, 38, true),
        (1, unused, false),
        (1, u32::MAX, false),
        (0, 35, false),
        (3, 35, false),
    ] {
        let encoded = wire::DurationCondition {
            kind: Some(wire::duration_condition::Kind::ObjectHasCounter(
                wire::DurationCounterCondition { object, counter },
            )),
        };
        assert_eq!(
            decode_duration_condition(encoded).is_ok(),
            valid,
            "{object}/{counter}"
        );
    }
}

#[test]
fn counter_duration_compatibility_wire_round_trips() {
    for &counter in vizier_rules::CounterKind::ALL {
        for object in [
            vizier_rules::DurationObject::Source,
            vizier_rules::DurationObject::Affected,
        ] {
            let value = vizier_rules::DurationCondition::ObjectHasCounter { object, counter };
            assert_eq!(
                decode_duration_condition(encode_duration_condition(value)).unwrap(),
                value
            );
        }
    }
}
use crate::state::{
    EffectDependencyId, EffectId, EffectKindId, GameInstanceId, ObjectReference, PredicateId,
    ReplacementClassId, ReplacementEffect, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource,
    SelectorId,
};

fn effect(kind: EffectKind) -> EffectState {
    EffectState {
        id: EntityId::try_from_parts(0, 1).expect("effect ID"),
        game: GameInstanceId::from_index(0),
        flow: None,
        source: RulesSource::Rule(RuleTag(8)),
        controller: Some(PlayerId(1)),
        created_at: Timestamp(3),
        duration: crate::state::Duration::Permanent,
        program: ProgramId::from_index(4),
        kind,
        captured: vec![crate::state::TypedValue::Integer(CheckedI64::new(2))],
    }
}

fn reference() -> ObjectReference {
    ObjectReference::Live(ObjectId::try_from_parts(2, 1).expect("object ID"))
}

#[test]
fn regeneration_receipts_distinguish_use_from_expiry() {
    use crate::state::{
        CauseRef, CommittedEvent, EventProvenance, MagicEventKind, REGENERATION_DESTROY_PREDICATE,
        REGENERATION_REPLACEMENT_CLASS, TransactionId, TypedValue, VisibilityScope,
    };
    use crate::wire::event::{decode_event, encode_event};
    use prost::Message;

    let mut shield = effect(EffectKind::Replacement(ReplacementEffect {
        proposal_kind: vizier_rules::ProposalKind::ZoneMove,
        predicate: Some(REGENERATION_DESTROY_PREDICATE),
        priority: REGENERATION_REPLACEMENT_CLASS,
        remaining: Some(CheckedI64::new(1)),
    }));
    shield.captured = vec![
        TypedValue::Object(reference()),
        TypedValue::AbilityDefinition(AbilityDefId::from_index(2)),
    ];
    let event = |kind| CommittedEvent {
        sequence: EventSeq(19),
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(8)),
            cause: CauseRef::Rule(RuleTag(8)),
            parent: None,
            transaction: TransactionId(3),
        },
        visibility: VisibilityScope::Public,
        kind,
    };
    let removed = event(MagicEventKind::EffectRemoved {
        effect: shield.id,
        before: Box::new(shield.clone()),
    });
    let used = event(MagicEventKind::RegenerationShieldUsed {
        effect: shield.id,
        before: Box::new(shield),
    });
    let removed_bytes = encode_event(&removed).encode_to_vec();
    let used_bytes = encode_event(&used).encode_to_vec();
    assert_ne!(removed_bytes, used_bytes);
    for (bytes, expected) in [(removed_bytes, removed), (used_bytes, used)] {
        let wire = wire::CommittedEvent::decode(bytes.as_slice()).expect("event");
        assert_eq!(
            decode_event(wire, vizier_core::MatchId([29; 16])).expect("effect event"),
            expected
        );
    }
}

fn capture_part(range: std::ops::Range<u16>) -> LayerPart {
    LayerPart {
        layer: ContinuousLayer::Color,
        operation: EffectKindId(11),
        capture_range: range,
        timestamp: Timestamp(4),
        depends_on: Vec::new(),
        reads: Vec::new(),
        writes: Vec::new(),
    }
}

#[test]
fn continuous_parts_preserve_legacy_and_sliced_captures() {
    let whole = capture_part(0..4);
    let encoded = encode_layer_part(&whole, 4);
    assert!(encoded.capture_range.is_none());
    assert_eq!(decode_layer_part(encoded, 4).unwrap(), whole);
    for ranges in [vec![0..4, 0..4], vec![0..2, 2..4], vec![0..0, 2..2]] {
        let mut value = effect(EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![reference()]),
            duration_conditions: Vec::new(),
            parts: ranges.into_iter().map(capture_part).collect(),
        }));
        value.captured = (1..=4)
            .map(|value| crate::state::TypedValue::Integer(CheckedI64::new(value)))
            .collect();
        let encoded = encode_effect(&value);
        let decoded = decode_effect(encoded.clone()).unwrap();
        assert_eq!(decoded, value);
        assert_eq!(encode_effect(&decoded), encoded);
    }
}

#[test]
fn continuous_capture_ranges_reject_invalid_bounds() {
    for (start, end) in [(2, 1), (0, 5), (5, 5), (0, 65_536), (65_536, 65_536)] {
        let mut encoded = encode_layer_part(&capture_part(0..4), 4);
        encoded.capture_range = Some(wire::EffectCaptureRange { start, end });
        let error = decode_layer_part(encoded, 4).unwrap_err();
        assert_eq!(error.kind, super::super::WireErrorKind::OutOfRange);
    }
    assert!(decode_capture_range(None, 65_536).is_err());
}

#[test]
fn every_effect_shape_round_trips() {
    let dependency: EffectId = EntityId::try_from_parts(1, 1).expect("dependency");
    let part = LayerPart {
        layer: ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify),
        operation: EffectKindId(11),
        capture_range: 0..1,
        timestamp: Timestamp(4),
        depends_on: vec![dependency],
        reads: vec![EffectDependencyId(1)],
        writes: vec![EffectDependencyId(2)],
    };
    let kinds = vec![
        EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Dynamic(SelectorId(3)),
            duration_conditions: Vec::new(),
            parts: vec![part.clone()],
        }),
        EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![reference()]),
            duration_conditions: vec![vizier_rules::DurationCondition::ObjectControlledBy {
                object: vizier_rules::DurationObject::Source,
                player: vizier_rules::DurationPlayer::EffectController,
            }],
            parts: vec![part.clone()],
        }),
        EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::LockedSpellToPermanent(vec![reference()]),
            duration_conditions: Vec::new(),
            parts: vec![part.clone()],
        }),
        EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::PerPart(vec![PartAffectedSet {
                part: 0,
                objects: vec![reference()],
            }]),
            duration_conditions: Vec::new(),
            parts: vec![part],
        }),
        EffectKind::Replacement(ReplacementEffect {
            proposal_kind: vizier_rules::ProposalKind::Damage,
            predicate: Some(PredicateId(2)),
            priority: ReplacementClassId(5),
            remaining: Some(CheckedI64::new(1)),
        }),
        EffectKind::Prevention(PreventionEffect {
            proposal_kind: vizier_rules::ProposalKind::Damage,
            predicate: None,
            priority: ReplacementClassId(6),
            shield: CheckedI64::new(3),
        }),
        EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: RuleTag(14),
            predicate: Some(PredicateId(4)),
            priority: -2,
        }),
        EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Requirement,
            query: RuleTag(17),
            predicate: None,
            priority: 0,
        }),
        EffectKind::DelayedTrigger(DelayedTriggerEffect {
            event_kind: RuleTag(15),
            ability: AbilityDefId::from_index(7),
            predicate: Some(PredicateId(8)),
            source_policy: SourceSnapshotPolicy::LastKnownAtTrigger,
            cancellation_cost: Some(CheckedI64::new(1)),
        }),
        EffectKind::Scheduled(ScheduledEffect {
            operation: EffectKindId(9),
            event_kind: RuleTag(16),
            armed_at: EventSeq(5),
            tracked: vec![reference()],
        }),
    ];

    for kind in kinds {
        let value = effect(kind);
        assert_eq!(decode_effect(encode_effect(&value)).expect("effect"), value);
    }

    let source = reference();
    let mut value = effect(EffectKind::Query(RuleQueryEffect {
        kind: RuleQueryKind::Restriction,
        query: RuleTag(18),
        predicate: None,
        priority: 0,
    }));
    value.duration = crate::state::Duration::WhileSourceRemainsTapped {
        source,
        tap_state_epoch: Timestamp(9),
    };
    assert_eq!(decode_effect(encode_effect(&value)).expect("effect"), value);
}
