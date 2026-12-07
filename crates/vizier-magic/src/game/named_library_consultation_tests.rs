use std::sync::OnceLock;

use vizier_core::{ActorId, ClientCommandId, MatchId};

use super::*;
use crate::game::{MagicCommandMeta, MagicOutcome, command::BoundaryPlan};
use crate::state::{ConditionalZoneMovePlan, ObjectReference, RulesSource};
use crate::{CardPack, CommandOrigin, ExecutionMode, MagicEngine};

#[cfg(feature = "allocation-profiling")]
#[path = "named_library_consultation_bench.rs"]
mod bench;

fn pack() -> CardPack {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    PACK.get_or_init(|| {
        let source = include_str!("../../../../fixtures/cards/supported-playtest.jsonl")
            .lines()
            .filter(|line| {
                ["Demonic Consultation", "Mountain", "Plains"]
                    .iter()
                    .any(|name| line.contains(&format!("\"name\":\"{name}\"")))
            })
            .collect::<Vec<_>>()
            .join("\n");
        CardPack::from_json_lines(&source).unwrap()
    })
    .clone()
}

fn board(count: usize, named_depth: Option<usize>) -> (MagicEngine, ObjectId, CardNameId) {
    let pack = pack();
    let mountain = pack.id_for_name("Mountain").unwrap();
    let plains = pack.id_for_name("Plains").unwrap();
    let consult = pack.id_for_name("Demonic Consultation").unwrap();
    let name = pack
        .catalog()
        .registries
        .card_names
        .id_for("Plains")
        .unwrap();
    let mut library = vec![mountain; count];
    if let Some(depth) = named_depth {
        library[count - 1 - depth] = plains;
    }
    library.push(consult);
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([81; 16]),
        [82; 32],
        pack,
        [(PlayerId(1), library), (PlayerId(2), vec![mountain; 2])],
        1,
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len(),
        count
    );
    (engine, source, name)
}

// Reference the pre-indexing lookup, including its first-match/first-successor
// behavior. The production planner still owns requests and knowledge events.
fn reference_movements<'a>(
    revealed: &[ObjectId],
    requests: &'a [ZoneChangeRequest],
    batch: &ZoneChangeBatch,
    mut comparison: impl FnMut(),
) -> Vec<(&'a ZoneChangeRequest, ObjectId)> {
    revealed
        .iter()
        .filter_map(|object| {
            let request = requests.iter().find(|request| {
                comparison();
                request.object == *object
            })?;
            let successor = batch
                .transitions
                .iter()
                .find(|transition| {
                    comparison();
                    transition.old_object == *object
                })?
                .successors
                .first()?
                .object
                .id;
            Some((request, successor))
        })
        .collect()
}

#[test]
fn consultation_index_preserves_reveal_order_and_first_successors() {
    let (engine, _, _) = board(30, None);
    let requests = library_exile_requests(&engine);
    let original = engine.zone_batch(&requests).unwrap();
    let revealed = requests[6..]
        .iter()
        .map(|request| request.object)
        .collect::<Vec<_>>();
    for variant in 0..6 {
        let mut batch = original.clone();
        match variant {
            0 => {}
            1 => batch.transitions.reverse(),
            2 => {
                batch.transitions[8].successors.clear();
            }
            3 => {
                batch.transitions.remove(9);
            }
            4 => {
                let mut duplicate = batch.transitions[8].clone();
                duplicate.successors.clear();
                batch.transitions.insert(0, duplicate);
            }
            5 => {
                let duplicate = batch.transitions[8].clone();
                batch.transitions[8].successors.clear();
                batch.transitions.push(duplicate);
            }
            _ => unreachable!(),
        }
        assert_eq!(
            revealed_movements(&requests[6..], &batch),
            reference_movements(&revealed, &requests, &batch, || {}),
            "variant {variant}"
        );
    }
}

fn library_exile_requests(engine: &MagicEngine) -> Vec<ZoneChangeRequest> {
    let query = engine.rules_query();
    initial_requests(
        query,
        query.location(ZoneKind::Library, Some(PlayerId(1))),
        query.location(ZoneKind::Exile, None),
        u64::MAX,
    )
}

#[test]
fn consultation_reveals_library_incarnations_before_moving_them() {
    for (count, depth) in [
        (5, None),
        (6, None),
        (7, Some(6)),
        (60, Some(0)),
        (60, Some(9)),
        (60, Some(59)),
        (2048, None),
    ] {
        let (engine, source, name) = board(count, depth);
        let query = engine.rules_query();
        let library = query.location(ZoneKind::Library, Some(PlayerId(1)));
        let named_depth = depth.filter(|depth| *depth >= 6);
        let expected_moves = named_depth.map_or(count, |depth| depth + 1);
        let cards = query
            .objects_in(library)
            .iter()
            .rev()
            .copied()
            .collect::<Vec<_>>();
        let (initial, remainder) = cards[..expected_moves].split_at(count.min(6));
        let rules_source = RulesSource::Object(ObjectReference::Live(source));
        let plan = BoundaryPlan {
            conditional_zone_moves: vec![ConditionalZoneMovePlan::ConsultLibrary {
                player: PlayerId(1),
                name,
                initial_exile: 6,
            }],
            ..BoundaryPlan::default()
        };
        let mut results = Vec::new();
        for mode in [ExecutionMode::Checked, ExecutionMode::Production] {
            let mut run = engine.clone();
            run.set_execution_mode(mode);
            let meta = MagicCommandMeta {
                match_id: run.match_id(),
                command_id: ClientCommandId(81),
                actor: ActorId(101),
                player: PlayerId(1),
                base_revision: run.state.revision,
                origin: CommandOrigin::Player,
            };
            let outcome = run.commit_prepared_plan(meta, rules_source.clone(), plan.clone(), None);
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            let ordered = run.batches().iter().flat_map(|batch| &batch.events);
            let mut moves = Vec::new();
            let mut observations = Vec::new();
            for event in ordered {
                match &event.kind {
                    MagicEventKind::ZoneChanged(batch) => {
                        moves.push((
                            event.sequence,
                            batch
                                .transitions
                                .iter()
                                .map(|transition| transition.old_object)
                                .collect::<Vec<_>>(),
                        ));
                    }
                    MagicEventKind::ObjectKnowledgeGranted {
                        viewer: PlayerId(2),
                        grants,
                        ..
                    } if grants.iter().any(|grant| remainder.contains(&grant.object)) => {
                        observations.push((
                            event.sequence,
                            grants.iter().map(|grant| grant.object).collect::<Vec<_>>(),
                        ));
                    }
                    _ => {}
                }
            }
            assert_eq!(moves[0].1, initial);
            if remainder.is_empty() {
                assert!(observations.is_empty());
                assert_eq!(moves.len(), 1);
            } else {
                assert_eq!(observations.len(), 1);
                assert_eq!(observations[0].1, remainder);
                assert!(moves[0].0 < observations[0].0 && observations[0].0 < moves[1].0);
                let misses = if named_depth.is_some() {
                    assert_eq!(moves[1].1, [*remainder.last().unwrap()]);
                    &remainder[..remainder.len() - 1]
                } else {
                    remainder
                };
                if !misses.is_empty() {
                    assert_eq!(moves.last().unwrap().1, misses);
                }
            }
            assert_eq!(run.objects_in(library).len(), count - expected_moves);
            assert_eq!(
                MagicEngine::production_replay(run.initial_state().clone(), run.batches()).unwrap(),
                run.state
            );
            results.push((run.state, run.batches));
        }
        assert_eq!(results[0], results[1]);
    }
}
