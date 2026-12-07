use super::*;
use crate::state::game_entity_store::GameEntityStore;
use crate::state::{GameEntityDirectory, GameInstanceId, MagicState, RelationKey};
use vizier_core::{DeterministicRng, MatchId, PlayerId};

#[track_caller]
fn counted(range: std::ops::Range<u32>) -> Tracked<std::ops::Range<u32>> {
    track(range, "test", Scope::Match, Rows::Entity)
}

fn one() -> Record {
    let mut rows = finish();
    assert_eq!(rows.len(), 1, "{rows:?}");
    rows.pop().unwrap()
}

#[test]
fn counts_actual_rows_before_filters_and_short_circuiting() {
    begin();
    assert_eq!(counted(0..20).find(|value| *value == 3), Some(3));
    assert_eq!(
        one().counts,
        Counts {
            invocations: 1,
            rows_visited: 4,
            end_observed: 0
        }
    );
    begin();
    assert_eq!(counted(0..6).filter(|value| value % 2 == 0).count(), 3);
    assert_eq!(
        one().counts,
        Counts {
            invocations: 1,
            rows_visited: 6,
            end_observed: 1
        }
    );
}

#[test]
fn unconsumed_iterators_and_length_queries_do_not_visit_rows() {
    begin();
    {
        let rows = counted(0..12);
        assert_eq!(rows.len(), 12);
        assert_eq!(rows.size_hint(), (12, Some(12)));
    }
    assert_eq!(
        one().counts,
        Counts {
            invocations: 1,
            rows_visited: 0,
            end_observed: 0
        }
    );
}

#[test]
fn mixed_ends_nth_and_fold_preserve_values_and_count_each_visit() {
    begin();
    let mut rows = counted(0..8);
    assert_eq!(rows.nth(2), Some(2));
    assert_eq!(rows.next_back(), Some(7));
    assert_eq!(rows.len(), 4);
    assert_eq!(rows.by_ref().sum::<u32>(), 18);
    assert_eq!(rows.next(), None);
    assert_eq!(rows.next_back(), None);
    assert_eq!(
        one().counts,
        Counts {
            invocations: 1,
            rows_visited: 8,
            end_observed: 1
        }
    );
}

#[test]
fn forwarding_attributes_preserve_the_initiating_call_site() {
    begin();
    let line = line!() + 1;
    let rows = counted(0..1);
    assert_eq!(rows.count(), 1);
    let record = one();
    assert_eq!(record.site.file, file!());
    assert_eq!(record.site.line, line);
}

#[test]
fn iterators_cannot_leak_counts_between_sessions() {
    let outside = counted(0..3);
    begin();
    let previous = counted(0..4);
    assert_eq!(one().counts.rows_visited, 0);
    begin();
    assert_eq!(outside.sum::<u32>(), 3);
    assert_eq!(previous.sum::<u32>(), 6);
    assert_eq!(counted(0..2).count(), 2);
    assert_eq!(
        one().counts,
        Counts {
            invocations: 1,
            rows_visited: 2,
            end_observed: 1
        }
    );
}

#[test]
fn thread_sessions_do_not_claim_transferred_iterators() {
    begin();
    let moved = counted(0..4);
    let child = std::thread::spawn(move || {
        begin();
        assert_eq!(counted(0..2).count(), 2);
        assert_eq!(moved.sum::<u32>(), 6);
        one()
    })
    .join()
    .unwrap();
    assert_eq!(child.counts.rows_visited, 2);
    assert_eq!(
        one().counts,
        Counts {
            invocations: 1,
            rows_visited: 0,
            end_observed: 0
        }
    );
}

#[test]
fn game_rows_directory_rows_and_vacant_slots_are_distinct() {
    let mut directory = GameEntityDirectory::<RelationKey>::new();
    let mut first = GameEntityStore::new(GameInstanceId::from_index(0));
    let mut second = GameEntityStore::new(GameInstanceId::from_index(1));
    let mut ids = Vec::new();
    for value in 0..4 {
        ids.push(first.insert_with(&mut directory, |_| value).unwrap());
    }
    for value in 4..6 {
        second.insert_with(&mut directory, |_| value).unwrap();
    }
    first.remove(&mut directory, ids[1]).unwrap();
    begin();
    assert_eq!(
        first.iter().map(|(_, value)| *value).collect::<Vec<_>>(),
        [0, 2, 3]
    );
    assert_eq!(
        second.iter().map(|(_, value)| *value).collect::<Vec<_>>(),
        [4, 5]
    );
    assert_eq!(directory.iter().count(), 5);
    assert_eq!(directory.slots().count(), 6);
    let rows = finish();
    assert_eq!(rows.len(), 4);
    for (scope, kind, visited) in [
        (Scope::Game(0), Rows::Entity, 3),
        (Scope::Game(1), Rows::Entity, 2),
        (Scope::Match, Rows::Directory, 5),
        (Scope::Match, Rows::Slot, 6),
    ] {
        let row = rows
            .iter()
            .find(|row| row.site.scope == scope && row.site.rows == kind)
            .unwrap();
        assert_eq!(
            row.counts,
            Counts {
                invocations: 1,
                rows_visited: visited,
                end_observed: 1
            }
        );
    }
}

fn empty_state() -> MagicState {
    let match_id = MatchId([1; 16]);
    let rng = DeterministicRng::new(match_id, [2; 32], 0).snapshot();
    MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).unwrap()
}

#[test]
fn deferred_game_adapters_keep_caller_scope_without_double_counting() {
    let state = empty_state();
    begin();
    let line = line!() + 1;
    let rows = state.active_objects();
    assert_eq!(rows.count(), 0);
    let record = one();
    assert_eq!(record.site.line, line);
    assert_eq!(record.site.file, file!());
    assert_eq!(
        record.site.scope,
        Scope::Game(state.active_game_id().index())
    );
    assert_eq!(
        record.counts,
        Counts {
            invocations: 1,
            rows_visited: 0,
            end_observed: 1
        }
    );

    begin();
    let line = line!() + 1;
    let rows = state.objects_in_game(GameInstanceId::from_index(99));
    assert_eq!(rows.count(), 0);
    let record = one();
    assert_eq!(record.site.line, line);
    assert_eq!(record.site.scope, Scope::Game(99));
    assert_eq!(record.counts.invocations, 1);

    begin();
    let line = line!() + 1;
    let rows = state.objects().iter();
    assert_eq!(rows.count(), 0);
    let record = one();
    assert_eq!(record.site.line, line);
    assert_eq!(record.site.scope, Scope::Match);
    assert_eq!(record.site.rows, Rows::Directory);
}

#[test]
fn record_visits_include_tombstones_before_live_filtering() {
    use crate::state::{ExtensionRecord, RecordOwner, RecordSchemaId, RecordStatus};
    let mut state = empty_state();
    let game = state.active_game_id();
    // Storage-only fixture: schema admission is outside the counter's contract.
    for status in [
        RecordStatus::Live,
        RecordStatus::Tombstone {
            removed_at: state.next_event,
        },
    ] {
        state
            .records_mut()
            .insert_with(|id| ExtensionRecord {
                id,
                game,
                schema: RecordSchemaId(1),
                owner: RecordOwner::Game(game),
                fields: vec![],
                status,
            })
            .unwrap();
    }
    let context = state.active_flow_context().unwrap();
    begin();
    let line = line!() + 1;
    let rows = context.records();
    assert_eq!(rows.count(), 1);
    let record = one();
    assert_eq!(record.site.line, line);
    assert_eq!(record.site.scope, Scope::Game(game.index()));
    assert_eq!(record.counts.rows_visited, 2);
}
