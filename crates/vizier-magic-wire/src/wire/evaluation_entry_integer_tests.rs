use super::*;
use crate::state::{
    ConditionalZoneMoveFollowup as Followup, ConditionalZoneMovePlan as Plan, DiscardCause,
    DrawInstruction, ObjectLocation, ObjectRole, RegionPlacement, ResolutionMutation as Mutation,
    TargetRef, ZoneChangeRequest,
};
use vizier_core::{CanonicalHasher, MatchId, ObjectId, PlayerId};

fn id(slot: u32) -> ObjectId {
    ObjectId::try_from_parts(slot, 1).unwrap()
}
fn hash(value: &EntryIntegerInstruction) -> vizier_core::Hash256 {
    let mut hash = CanonicalHasher::new(b"entry-integer-test");
    hash.value(value);
    hash.finish()
}

fn frozen_mutations() -> EntryIntegerInstruction {
    let draw = DrawInstruction {
        player: PlayerId(1),
        count: 1,
        observation: None,
    };
    let mut request = ZoneChangeRequest::move_to(
        id(4),
        crate::state::GameInstanceId::from_index(0),
        ObjectLocation {
            region: crate::state::RegionId::from_index(7),
            container: None,
        },
        RegionPlacement::Position(2),
        ObjectRole::ZoneCard,
    );
    request.face_down = Some(None);
    request.cast_method = Some(Some(crate::state::RuleTag(53)));
    request.chosen_split_face = Some(vizier_content_magic::FaceDefId::from_index(1));
    request
        .entering_designations
        .push(crate::state::DesignationState {
            id: crate::state::DesignationOccurrenceId(1),
            kind: crate::state::CHOSEN_INTEGER_DESIGNATION,
            slot: 0,
            value: crate::state::TypedValue::Integer(2.into()),
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(53)),
            created_at: crate::state::Timestamp(3),
            duration: crate::state::Duration::Permanent,
        });
    let effect = crate::state::EffectId::try_from_parts(8, 1).unwrap();
    let entry = AttackingEntry {
        controller: PlayerId(1),
        defender: TargetRef::Player(PlayerId(2)),
        defending_player: PlayerId(2),
    };
    EntryIntegerInstruction {
        complete: true,
        match_id: MatchId([5; 16]),
        values: Vec::new(),
        recorded: Some(vec![id(4), id(5)]),
        copies_settled: true,
        answered: vec![id(4)],
        defenders: vec![(id(4), TargetRef::Player(PlayerId(2)))],
        mutations: vec![
            Mutation::EnterAttacking {
                target: id(4),
                entry: entry.clone(),
            },
            Mutation::Events(vec![crate::state::MagicEventKind::ObjectCounterChanged {
                object: id(4),
                kind: crate::state::CounterKindId(39),
                before: 1.into(),
                after: 2.into(),
                by: None,
            }]),
            Mutation::Library(crate::state::LibraryEdit::Shuffle(
                crate::state::LibraryShuffle {
                    player: PlayerId(1),
                    excluded: vec![id(4), id(5)],
                },
            )),
            Mutation::Library(crate::state::LibraryEdit::Reorder(
                crate::state::LibraryReorder {
                    deck: crate::state::ReorderedDeck::Library,
                    player: PlayerId(1),
                    objects: vec![id(5), id(4)],
                    end: crate::state::LibraryEnd::Bottom,
                    random: true,
                },
            )),
            Mutation::RevealKnowledge(vec![crate::state::MagicEventKind::ObjectKnowledgeGranted {
                game: crate::state::GameInstanceId::from_index(0),
                viewer: PlayerId(2),
                grants: vec![crate::state::ObjectKnowledgeGrant {
                    id: crate::state::KnowledgeGrantId(9),
                    game: crate::state::GameInstanceId::from_index(0),
                    object: id(4),
                    facts: crate::state::KnowledgeMask::ALL,
                    source: crate::state::RulesSource::Rule(crate::state::RuleTag(701_020)),
                    created_at: crate::state::Timestamp(3),
                    duration: crate::state::Duration::Permanent,
                }],
                observation: None,
            }]),
            Mutation::Reveal(id(4)),
            Mutation::Draw(draw),
            Mutation::RandomDiscard(RandomDiscardInstruction {
                player: PlayerId(1),
                count: 1,
                cause: DiscardCause::Effect,
                library_top: vec![id(4)],
                selection: None,
            }),
            Mutation::ZoneChanges(vec![request.clone(), ZoneChangeRequest::retire(id(5))]),
            Mutation::ConditionalZoneMove(Plan::Single {
                request: request.clone(),
                then: vec![
                    Followup::EnterAttacking(entry.clone()),
                    Followup::Draw(draw),
                    Followup::ZoneChanges(vec![request.clone()]),
                    Followup::ReleaseLinkedExiles {
                        source: id(6),
                        actor: PlayerId(2),
                    },
                ],
            }),
            Mutation::ConditionalZoneMove(Plan::BatchWithDraws {
                requests: vec![(request.clone(), draw)],
            }),
            Mutation::ConditionalZoneMove(Plan::BatchWithControlLoss {
                requests: vec![request.clone()],
                watcher: crate::state::ArrivalControlLoss {
                    effect,
                    source: crate::state::ObjectReference::Live(id(6)),
                    controller: PlayerId(1),
                    program: vizier_content_magic::ProgramId::from_index(7),
                    ability: vizier_content_magic::AbilityDefId::from_index(8),
                },
            }),
            Mutation::ConditionalZoneMove(Plan::AuraReanimation {
                request: Some(request.clone()),
                binding: crate::state::AuraReanimationBinding {
                    effect,
                    aura: id(6),
                    controller: PlayerId(1),
                    program: vizier_content_magic::ProgramId::from_index(7),
                    departure: vizier_content_magic::AbilityDefId::from_index(8),
                },
            }),
            Mutation::ConditionalZoneMove(Plan::ConsultLibrary {
                player: PlayerId(2),
                name: vizier_content_magic::CardNameId::from_index(9),
                initial_exile: u64::MAX,
            }),
            Mutation::ReleaseLinkedExiles {
                source: id(6),
                actor: PlayerId(2),
            },
            Mutation::ApplyMovedObjectEffects {
                target: id(4),
                continuous_effect: Some(effect),
                replacement_effect: Some(effect),
                ability: Some(vizier_content_magic::AbilityDefId::from_index(1)),
                source: crate::state::ObjectReference::Live(id(6)),
                controller: PlayerId(1),
                program: vizier_content_magic::ProgramId::from_index(1),
                counter_change: Some((1, 2)),
                suspect: true,
                unearth: Some(vizier_content_magic::AbilityDefId::from_index(2)),
                haste_effect: Some(effect),
                schedule_effect: Some(effect),
                keyword_until_next_turn: Some((
                    effect,
                    vizier_content_magic::KeywordAbilityId::from_index(2),
                )),
            },
            Mutation::CaptureTurnStart(PlayerId(1)),
            Mutation::CompleteOpeningRound,
            Mutation::ConditionalZoneMove(Plan::Meld {
                requests: vec![request.clone(), ZoneChangeRequest::retire(id(5))],
                result: vizier_content_magic::CardDefId::from_index(3),
                entry_designations: request.entering_designations.clone(),
                controller: PlayerId(1),
                attacking: Some(entry.clone()),
            }),
        ],
    }
}

pub(in crate::wire::evaluation) fn frozen_mutations_round_trip_and_refuse_unknown_tags() {
    let value = frozen_mutations();
    let restored = decode(encode(&value)).unwrap();
    assert_eq!(restored, value);
    assert_eq!(hash(&restored), hash(&value));
    let mut unrecorded = restored.clone();
    unrecorded.recorded = None;
    assert_ne!(hash(&unrecorded), hash(&value));
    let mut changed = restored.clone();
    let Some(Mutation::ApplyMovedObjectEffects { suspect, .. }) = changed
        .mutations
        .iter_mut()
        .find(|mutation| matches!(mutation, Mutation::ApplyMovedObjectEffects { .. }))
    else {
        panic!("moved object followup");
    };
    *suspect = false;
    assert_ne!(
        hash(&changed),
        hash(&value),
        "pending suspect commits to the successor operation"
    );
    let mut changed = restored.clone();
    changed.answered.push(id(9));
    assert_ne!(hash(&changed), hash(&value));
    let mut changed = restored.clone();
    let Some(Mutation::ZoneChanges(requests)) = changed
        .mutations
        .iter_mut()
        .find(|mutation| matches!(mutation, Mutation::ZoneChanges(_)))
    else {
        panic!("zone mutations");
    };
    requests[0].entering_designations[0].value = crate::state::TypedValue::Integer(3.into());
    assert_ne!(hash(&changed), hash(&value));
    let mut invalid = encode(&value);
    invalid.mutations[0].kind = 99;
    assert!(decode(invalid).is_err());
    let mut invalid = encode(&value);
    invalid
        .mutations
        .iter_mut()
        .find(|mutation| mutation.kind == 16)
        .unwrap()
        .events
        .clear();
    assert!(decode(invalid).is_err());
    let mut changed = restored.clone();
    let Some(Mutation::RevealKnowledge(events)) = changed
        .mutations
        .iter_mut()
        .find(|mutation| matches!(mutation, Mutation::RevealKnowledge(_)))
    else {
        panic!("reveal");
    };
    let crate::state::MagicEventKind::ObjectKnowledgeGranted { viewer, .. } = &mut events[0] else {
        panic!("grant");
    };
    *viewer = PlayerId(1);
    assert_ne!(hash(&changed), hash(&value));
    let mut changed = restored.clone();
    let Some(Mutation::Library(crate::state::LibraryEdit::Reorder(reorder))) =
        changed.mutations.iter_mut().find(|mutation| {
            matches!(
                mutation,
                Mutation::Library(crate::state::LibraryEdit::Reorder(_))
            )
        })
    else {
        panic!("library reorder");
    };
    reorder.objects.reverse();
    assert_ne!(hash(&changed), hash(&value));
    let mut invalid = encode(&value);
    let zone_mutation = invalid
        .mutations
        .iter_mut()
        .find(|mutation| !mutation.moves.is_empty())
        .expect("encoded zone mutations");
    zone_mutation.moves[0].reason = 99;
    assert!(decode(invalid).is_err());
    let mut invalid = encode(&value);
    let reanimation = invalid
        .mutations
        .iter_mut()
        .filter_map(|mutation| mutation.conditional.as_mut())
        .find_map(|mutation| mutation.aura_reanimation.as_mut())
        .expect("pending Aura reanimation");
    reanimation.aura = reanimation
        .request
        .as_ref()
        .and_then(|request| request.object);
    assert!(decode(invalid).is_err());
    let mut invalid = encode(&value);
    invalid.match_id = None;
    assert!(decode(invalid).is_err());
}
