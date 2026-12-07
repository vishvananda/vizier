use super::{
    EvaluatedProposal, EvaluationGroup, TargetRef, decode, decode_proposal, encode,
    encode_proposal, private,
};
use crate::state::{EvaluatedZoneMove, ObjectLocation, RegionId};
use vizier_core::PlayerId;

fn proposal_values() -> Vec<EvaluatedProposal> {
    let target = TargetRef::Player(PlayerId(2));
    let destination = ObjectLocation {
        region: RegionId::from_index(8),
        container: None,
    };
    let controller = PlayerId(1);
    let tapped = EvaluatedZoneMove {
        enters_tapped: true,
        ..EvaluatedZoneMove::ordinary(target.clone(), destination, controller)
    };
    vec![
        EvaluatedProposal::Draw {
            player: controller,
            count: 0,
        },
        EvaluatedProposal::Draw {
            player: controller,
            count: 3,
        },
        EvaluatedProposal::ZoneMove(tapped.clone()),
        EvaluatedProposal::ZoneMoveBatch {
            moves: vec![
                EvaluatedZoneMove::ordinary(target, destination, controller),
                tapped,
            ],
        },
    ]
}

#[test]
fn buffered_proposals_preserve_owned_operands() {
    for proposal in proposal_values() {
        assert_eq!(
            decode_proposal(encode_proposal(&proposal)).unwrap(),
            proposal
        );
    }
    let group = EvaluationGroup::ZoneMoveThen {
        movement: EvaluatedZoneMove {
            target: TargetRef::Player(PlayerId(2)),
            destination: ObjectLocation {
                region: RegionId::from_index(8),
                container: None,
            },
            controller: PlayerId(1),
            enters_tapped: true,
        },
        effects: proposal_values(),
    };
    assert_eq!(decode(encode(&group)).unwrap(), group);
}

#[test]
fn buffered_proposals_reject_invalid_counts_and_group_members() {
    for proposal in [
        EvaluatedProposal::Draw {
            player: PlayerId(1),
            count: -1,
        },
        EvaluatedProposal::ZoneMoveBatch { moves: Vec::new() },
    ] {
        assert!(decode_proposal(encode_proposal(&proposal)).is_err());
    }
    let mut group = EvaluationGroup::Simultaneous {
        maximum: 2,
        effects: proposal_values(),
    };
    assert!(decode(encode(&group)).is_err());
    let EvaluationGroup::Simultaneous { effects, .. } = &mut group else {
        unreachable!()
    };
    // Even one well-formed draw is not a simultaneous zone-move member.
    effects.truncate(1);
    assert!(decode(encode(&group)).is_err());
    assert!(decode_proposal(private::EvaluatedProposal { kind: None }).is_err());
}

#[test]
fn buffered_damage_preserves_homogeneous_batches_and_rejects_mixed_domains() {
    time_travel_counter_groups_round_trip_and_refuse_unknown_kinds();
    let damage = EvaluatedProposal::Damage {
        target: TargetRef::Player(PlayerId(2)),
        amount: 4,
    };
    let batch = EvaluatedProposal::DamageBatch {
        recipients: vec![(TargetRef::Player(PlayerId(2)), 4)],
    };
    for proposal in [&damage, &batch] {
        assert_eq!(
            decode_proposal(encode_proposal(proposal)).unwrap(),
            *proposal
        );
    }
    let group = EvaluationGroup::Simultaneous {
        maximum: 2048,
        effects: vec![damage.clone(); 1025],
    };
    assert_eq!(decode(encode(&group)).unwrap(), group);
    for effects in [
        vec![damage.clone(), proposal_values()[2].clone()],
        vec![batch.clone()],
        vec![damage.clone(); 3],
    ] {
        assert!(
            decode(encode(&EvaluationGroup::Simultaneous {
                maximum: 2,
                effects
            }))
            .is_err()
        );
    }
    let mut encoded = encode_proposal(&batch);
    let Some(private::evaluated_proposal::Kind::DamageBatch(value)) = &mut encoded.kind else {
        unreachable!()
    };
    value.result = Some(3);
    assert!(decode_proposal(encoded).is_err());
    let deferred = EvaluationGroup::ZoneMoveThen {
        movement: EvaluatedZoneMove::ordinary(
            TargetRef::Player(PlayerId(2)),
            ObjectLocation {
                region: RegionId::from_index(8),
                container: None,
            },
            PlayerId(1),
        ),
        effects: vec![damage],
    };
    assert!(decode(encode(&deferred)).is_err());
}

fn time_travel_counter_groups_round_trip_and_refuse_unknown_kinds() {
    let target = TargetRef::Player(PlayerId(1));
    let counter_kind = vizier_content_magic::CounterKind::Time.runtime_tag();
    let proposal = EvaluatedProposal::CounterChange {
        target: target.clone(),
        counter_kind,
        amount: -1,
    };
    let group = EvaluationGroup::Simultaneous {
        maximum: 3,
        effects: vec![proposal.clone()],
    };
    assert_eq!(decode(encode(&group)).unwrap(), group);
    let batch = EvaluatedProposal::CounterChangeBatch {
        changes: vec![(target, counter_kind, 1)],
    };
    assert_eq!(decode_proposal(encode_proposal(&batch)).unwrap(), batch);
    let mut encoded = encode_proposal(&proposal);
    let Some(private::evaluated_proposal::Kind::CounterChange(value)) = &mut encoded.kind else {
        panic!("counter change");
    };
    value.counter_kind = i64::MAX;
    assert!(decode_proposal(encoded).is_err());
    let mut oversized = encode(&group);
    oversized.effects.push(encode_proposal(&proposal));
    oversized.kind = Some(private::evaluation_group::Kind::SimultaneousMaximum(1));
    assert!(decode(oversized).is_err());
}
