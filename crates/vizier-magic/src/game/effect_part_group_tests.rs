use super::*;
use crate::state::{EffectKindId, GameInstanceId, RuleTag, Timestamp};

fn effect(value: i64) -> EffectState {
    EffectState {
        id: EffectId::from_parts(0, 1),
        game: GameInstanceId::from_index(0),
        flow: None,
        source: RulesSource::Rule(RuleTag(1)),
        controller: Some(PlayerId(1)),
        created_at: Timestamp(1),
        duration: Duration::Permanent,
        program: vizier_content_magic::ProgramId::from_index(0),
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(Vec::new()),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Color,
                operation: EffectKindId(1),
                capture_range: 0..1,
                timestamp: Timestamp(1),
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![TypedValue::Integer(value.into())],
    }
}

#[test]
fn group_parts_keep_distinct_operands() {
    let mut combined = effect(3);
    append_continuous_parts(&mut combined, effect(7)).unwrap();
    let EffectKind::Continuous(continuous) = &combined.kind else {
        unreachable!()
    };
    assert_eq!(continuous.parts.len(), 2);
    for (part, value) in continuous.parts.iter().zip([3, 7]) {
        assert_eq!(
            part.captures(&combined.captured).unwrap(),
            [TypedValue::Integer(value.into())]
        );
    }
    assert_eq!(combined.id, effect(3).id);
    assert!(is_simple_continuous_mutation(
        &vizier_content_magic::StaticOperation::GrantCapturedLandTypeLandwalk {
            target_capture: 0,
            land_type_capture: 1,
        }
    ));
}

#[test]
fn incompatible_or_oversized_groups_fail_without_mutating_the_owner() {
    let mut other_controller = effect(7);
    other_controller.controller = Some(PlayerId(2));
    let mut invalid_range = effect(7);
    let EffectKind::Continuous(continuous) = &mut invalid_range.kind else {
        unreachable!()
    };
    continuous.parts[0].capture_range = 0..2;
    let mut too_many_captures = effect(7);
    too_many_captures
        .captured
        .resize(usize::from(u16::MAX), TypedValue::Bool(false));
    let mut query = effect(7);
    query.kind = EffectKind::Query(crate::state::RuleQueryEffect {
        kind: crate::state::RuleQueryKind::Restriction,
        query: RuleTag(1),
        predicate: None,
        priority: 0,
    });
    for invalid in [other_controller, invalid_range, too_many_captures, query] {
        let mut combined = effect(3);
        assert_eq!(
            append_continuous_parts(&mut combined, invalid),
            Err(EngineFault::Characteristics)
        );
        assert_eq!(combined, effect(3));
    }
    assert!(
        vizier_content_magic::StaticOperation::CantBeBlocked { target_capture: 0 }
            .characteristic_target_capture()
            .is_err()
    );
}
