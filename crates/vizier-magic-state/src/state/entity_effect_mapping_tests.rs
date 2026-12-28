use crate::state::*;
use vizier_content_magic::{AbilityDefId, ProgramId};
use vizier_core::PlayerId;

type Kind = EffectKind<u32, u32, u32, u32>;
type Facts = EffectState<u32, u32, u32, u32, u32, u32, Kind, u32>;

fn continuous(affected: AffectedSetPolicy<u32>) -> Kind {
    EffectKind::Continuous(ContinuousEffect {
        affected,
        duration_conditions: vec![vizier_rules::DurationCondition::ObjectIsTapped {
            object: vizier_rules::DurationObject::Source,
        }],
        parts: vec![LayerPart {
            layer: ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify),
            operation: EffectKindId(23),
            capture_range: 1..3,
            timestamp: 31,
            depends_on: vec![41, 43, 41],
            reads: vec![EffectDependencyId(2), EffectDependencyId(4)],
            writes: vec![EffectDependencyId(6)],
        }],
    })
}

fn facts(kind: Kind) -> Facts {
    EffectState {
        id: 1,
        game: 2,
        flow: Some(3),
        source: 5,
        controller: Some(PlayerId(2)),
        created_at: 7,
        duration: 11,
        program: ProgramId::from_index(13),
        kind,
        captured: vec![17, 19, 17],
    }
}

fn mapped(kind: &Kind, delta: u32) -> Kind {
    kind.try_map_references(
        |object| Ok::<_, ()>(*object + delta),
        |time| Ok(*time + delta),
        |effect| Ok(*effect + delta),
        |event| Ok(*event + delta),
    )
    .unwrap()
}

#[test]
fn effect_mapping_keeps_grouped_operands_dependencies_and_scoped_occurrences() {
    let original = facts(continuous(AffectedSetPolicy::PerPart(vec![
        PartAffectedSet {
            part: 0,
            objects: vec![51, 53, 51],
        },
        PartAffectedSet {
            part: 1,
            objects: vec![53],
        },
    ])));
    let result = original
        .try_map_parts(
            |id, game, flow| {
                assert_eq!((*id, *game, *flow), (1, 2, Some(3)));
                Ok::<_, ()>((*id + 100, *game + 100, flow.map(|value| value + 100)))
            },
            |source| Ok(*source + 100),
            |time| Ok(*time + 100),
            |duration| Ok(*duration + 100),
            |kind| Ok(mapped(kind, 100)),
            |value| Ok(*value + 100),
        )
        .unwrap();
    assert_eq!(
        (
            result.id,
            result.game,
            result.flow,
            result.source,
            result.created_at,
            result.duration
        ),
        (101, 102, Some(103), 105, 107, 111)
    );
    assert_eq!(result.controller, original.controller);
    assert_eq!(result.program, original.program);
    assert_eq!(result.captured, vec![117, 119, 117]);
    let EffectKind::Continuous(parts) = result.kind else {
        panic!("continuous");
    };
    assert_eq!(
        parts.affected,
        AffectedSetPolicy::PerPart(vec![
            PartAffectedSet {
                part: 0,
                objects: vec![151, 153, 151]
            },
            PartAffectedSet {
                part: 1,
                objects: vec![153]
            },
        ])
    );
    let part = &parts.parts[0];
    assert_eq!(part.timestamp, 131);
    assert_eq!(part.depends_on, vec![141, 143, 141]);
    assert_eq!(part.captures(&result.captured), Some([119, 117].as_slice()));
    let EffectKind::Continuous(before) = &original.kind else {
        panic!("continuous");
    };
    assert_eq!(parts.duration_conditions, before.duration_conditions);
    assert_eq!(part.reads, before.parts[0].reads);
    assert_eq!(part.writes, before.parts[0].writes);
    assert_eq!(part.layer, before.parts[0].layer);
    assert_eq!(part.operation, before.parts[0].operation);
}

#[test]
fn effect_mapping_preserves_every_family_and_affected_policy() {
    let kinds: Vec<Kind> = vec![
        EffectKind::Replacement(ReplacementEffect {
            proposal_kind: vizier_rules::ProposalKind::Damage,
            predicate: Some(PredicateId(3)),
            priority: ReplacementClassId(7),
            remaining: Some(2.into()),
        }),
        EffectKind::Prevention(PreventionEffect {
            proposal_kind: vizier_rules::ProposalKind::Damage,
            predicate: Some(PredicateId(5)),
            priority: ReplacementClassId(9),
            shield: 4.into(),
        }),
        EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: RuleTag(11),
            predicate: Some(PredicateId(13)),
            priority: -3,
        }),
        EffectKind::DelayedTrigger(DelayedTriggerEffect {
            event_kind: RuleTag(17),
            ability: AbilityDefId::from_index(19),
            predicate: Some(PredicateId(23)),
            source_policy: SourceSnapshotPolicy::LastKnownAtCreation,
            cancellation_cost: Some(3.into()),
        }),
    ];
    for kind in kinds {
        assert_eq!(mapped(&kind, 100), kind);
    }
    for (before, after) in [
        (
            AffectedSetPolicy::Dynamic(SelectorId(5)),
            AffectedSetPolicy::Dynamic(SelectorId(5)),
        ),
        (
            AffectedSetPolicy::Locked(vec![1, 2, 1]),
            AffectedSetPolicy::Locked(vec![101, 102, 101]),
        ),
        (
            AffectedSetPolicy::LockedSpellToPermanent(vec![1, 2, 1]),
            AffectedSetPolicy::LockedSpellToPermanent(vec![101, 102, 101]),
        ),
    ] {
        let EffectKind::Continuous(result) = mapped(&continuous(before), 100) else {
            panic!("continuous");
        };
        assert_eq!(result.affected, after);
    }
    let value: Kind = EffectKind::Scheduled(ScheduledEffect {
        operation: EffectKindId(1),
        event_kind: RuleTag(2),
        armed_at: 3,
        tracked: vec![5, 7, 5],
    });
    assert_eq!(
        mapped(&value, 100),
        EffectKind::Scheduled(ScheduledEffect {
            operation: EffectKindId(1),
            event_kind: RuleTag(2),
            armed_at: 103,
            tracked: vec![105, 107, 105]
        })
    );
}

#[test]
fn effect_mapping_propagates_nested_binding_failures_without_mutation() {
    let original = continuous(AffectedSetPolicy::Locked(vec![1, 2]));
    let before = original.clone();
    for failure in 0..3 {
        let result = original.try_map_references(
            |object| if failure == 0 { Err(()) } else { Ok(*object) },
            |time| if failure == 1 { Err(()) } else { Ok(*time) },
            |effect| if failure == 2 { Err(()) } else { Ok(*effect) },
            |event| Ok(*event),
        );
        assert_eq!(result, Err(()));
        assert_eq!(original, before);
    }
    let original = facts(original);
    let before = original.clone();
    let result = original.try_map_parts(
        |id, game, flow| Ok::<_, ()>((*id, *game, *flow)),
        |value| Ok(*value),
        |value| Ok(*value),
        |value| Ok(*value),
        |kind| Ok(kind.clone()),
        |_| Err::<u32, _>(()),
    );
    assert_eq!(result, Err(()));
    assert_eq!(original, before);
}
