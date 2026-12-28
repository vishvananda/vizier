use super::*;

#[test]
fn profile_counts_cache_hits_invalidations_and_parent_work() {
    use crate::state::profile::{begin_transition_counts, finish_transition_counts};

    let mut memos = Memos::default();
    let isolated = ObjectId::from_parts(0, 1);
    let board = ObjectId::from_parts(1, 1);
    let absent = ObjectId::from_parts(2, 1);
    begin_transition_counts();
    memos.keep(1, isolated, (Some(PlayerId(1)), None), Reads::Isolated);
    memos.keep(1, board, (Some(PlayerId(2)), None), Reads::Board);
    assert_eq!(
        memos.find::<Controller>(1, isolated),
        Some((Some(PlayerId(1)), None))
    );
    memos.inherit(2, 1, Change::Objects(ChangedObjects::new()));
    assert!(memos.find::<Controller>(2, board).is_none());
    assert_eq!(
        memos.find::<Controller>(2, isolated),
        Some((Some(PlayerId(1)), None))
    );
    assert_eq!(
        memos.find::<Controller>(2, isolated),
        Some((Some(PlayerId(1)), None))
    );
    assert!(memos.find::<Controller>(2, absent).is_none());
    memos.inherit(3, 2, Change::Objects(smallvec::smallvec![isolated]));
    assert!(memos.find::<Controller>(3, isolated).is_none());
    assert!(memos.find::<Controller>(999, absent).is_none());
    memos.flatten(2);
    memos.inherit(40, 999, Change::Objects(ChangedObjects::new()));
    let counts = finish_transition_counts();
    assert_eq!(counts.memo_lookup_calls, 7);
    assert_eq!(counts.memo_lookup_probes, 10);
    assert_eq!(counts.memo_lookup_direct_hits, 2);
    assert_eq!(counts.memo_lookup_inherited_hits, 1);
    assert_eq!(counts.memo_lookup_board_misses, 1);
    assert_eq!(counts.memo_lookup_object_misses, 1);
    assert_eq!(counts.memo_lookup_other_misses, 2);
    assert_eq!(counts.memo_lookup_miss_probes, 6);
    assert_eq!(counts.memo_layer_insertions, 3);
    assert_eq!(counts.memo_inherit_attempts, 3);
    assert_eq!(counts.memo_inherit_layers, 2);
    assert_eq!(counts.memo_inherit_missing_parent, 1);
    assert_eq!(counts.memo_flattenings, 1);
    assert_eq!(counts.memo_flatten_ancestors, 1);
    assert_eq!(counts.memo_keep_isolated, 1);
    assert_eq!(counts.memo_keep_board, 1);
}

/// A match that a server moves between threads changes on each of them.
#[test]
fn a_state_that_returns_to_a_thread_does_not_read_its_old_answers() {
    let object = ObjectId::from_parts(0, 1);
    let bystander = ObjectId::from_parts(1, 1);
    let epoch = MemoEpoch::fresh();
    let keep = |player| {
        MEMOS.with_borrow_mut(|memos| {
            for id in [object, bystander] {
                let value: Controller = (Some(PlayerId(player)), None);
                memos.keep(epoch.characteristics(), id, value, Reads::Isolated);
            }
        });
    };
    let find =
        |id| MEMOS.with_borrow_mut(|memos| memos.find::<Controller>(epoch.characteristics(), id));
    keep(1);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            keep(1);
            epoch.renew_after_with_sharing(
                epoch.derived(),
                epoch.characteristics(),
                epoch.is_shared(),
                Change::Objects(smallvec::smallvec![object]),
            );
            assert!(find(object).is_none());
            assert_eq!(find(bystander), Some((Some(PlayerId(1)), None)));
        });
    });
    assert!(find(object).is_none());
}

#[test]
fn evicted_tables_release_every_answer_before_reusing_capacity() {
    let object = ObjectId::from_parts(0, 1);
    let value = Arc::new(CurrentCharacteristics {
        name: vizier_content_magic::CardNameId::from_index(0),
        colors: vizier_content_magic::ColorSet::default(),
        type_line: vizier_content_magic::TypeLine {
            supertypes: vizier_content_magic::TypeList::default(),
            card_types: vizier_content_magic::TypeList::default(),
            subtypes: vizier_content_magic::TypeList::default(),
        },
        abilities: vizier_content_magic::TypeList::default(),
        keywords: vizier_content_magic::TypeList::default(),
        controller: Some(PlayerId(1)),
        power: None,
        toughness: None,
        base: None,
        loyalty: None,
        defense: None,
        text_substitutions: Vec::new(),
        mana_replacements: Vec::new(),
        landwalk_land_types: Vec::new(),
        landwalk_snow_land_types: Vec::new(),
    });
    let references = Arc::strong_count(&value);
    let mut memos = Memos::default();
    memos.keep(1, object, value.clone(), Reads::Board);
    memos.keep(1, object, WithoutStatic(value.clone()), Reads::Isolated);
    memos.keep(1, object, EarlyWithoutStatic(value.clone()), Reads::Board);
    memos.keep(
        1,
        object,
        PermanentSetCharacteristics {
            name: value.name,
            colors: value.colors,
            type_line: value.type_line.clone(),
            abilities: value.abilities.clone(),
            controller: value.controller,
            keywords: value.keywords.clone(),
        },
        Reads::Board,
    );
    memos.keep(1, object, (Some(PlayerId(1)), None), Reads::Isolated);
    let key = (PlayerId(1), 9);
    memos
        .ensure(1)
        .cold_mut()
        .variable_ranges
        .insert(key, Some((1, 3, Vec::new())));
    let capacity = memos.get(1).unwrap().derived.capacity();
    assert!(capacity > 0 && capacity <= MAX_RECYCLED_TABLE_CAPACITY);
    for epoch in 2..=u64::try_from(KEPT_EPOCHS).unwrap() {
        memos.ensure(epoch);
    }
    let next = u64::try_from(KEPT_EPOCHS).unwrap() + 1;
    memos.inherit(next, next - 1, Change::Objects(ChangedObjects::new()));
    assert!(memos.get(1).is_none());
    assert_eq!(Arc::strong_count(&value), references);
    assert_eq!(memos.get(next).unwrap().derived.capacity(), capacity);
    assert!(
        memos
            .find::<Arc<CurrentCharacteristics>>(next, object)
            .is_none()
    );
    assert!(memos.find::<WithoutStatic>(next, object).is_none());
    assert!(memos.find::<EarlyWithoutStatic>(next, object).is_none());
    assert!(
        memos
            .find::<PermanentSetCharacteristics>(next, object)
            .is_none()
    );
    assert!(memos.find::<Controller>(next, object).is_none());
    assert!(matches!(
        memos.find_variable_range(next, key),
        Remembered::Unknown
    ));
    let memo = memos.get(next).unwrap();
    assert_eq!(memo.parent.as_ref().unwrap().epoch, next - 1);
    assert_eq!(memo.depth, 1);
    memos.keep(next, object, (Some(PlayerId(2)), None), Reads::Isolated);
    assert_eq!(
        memos.find::<Controller>(next, object),
        Some((Some(PlayerId(2)), None))
    );
    assert!(memos.find::<Controller>(2, object).is_none());
}

#[test]
fn recycled_tables_drop_values_and_release_oversized_capacity() {
    let value = Arc::new(7);
    let mut table = FastMap::default();
    table.insert(1_u64, value.clone());
    let capacity = table.capacity();
    clear_for_reuse(&mut table);
    assert_eq!(table.capacity(), capacity);
    assert!(table.is_empty());
    assert_eq!(Arc::strong_count(&value), 1);
    table.reserve(MAX_RECYCLED_TABLE_CAPACITY + 1);
    table.insert(2, value.clone());
    assert!(table.capacity() > MAX_RECYCLED_TABLE_CAPACITY);
    clear_for_reuse(&mut table);
    assert_eq!(table.capacity(), 0);
    assert!(table.is_empty());
    assert_eq!(Arc::strong_count(&value), 1);
}

#[test]
fn checked_derivation_reuses_proof_and_checks_inherited_answers_again() {
    let match_id = vizier_core::MatchId([9; 16]);
    let rng = vizier_core::DeterministicRng::new(match_id, [10; 32], 0).snapshot();
    let state = MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).unwrap();
    let state = &state;
    state.memo_epoch.renew();
    let object = ObjectId::from_parts(0, 1);
    let value: Controller = (Some(PlayerId(1)), None);
    let mut derivations = 0;
    let mut read = |state: &MagicState| {
        derive::<Controller>(state, object, "test controller", || {
            derivations += 1;
            Ok(value)
        })
        .unwrap()
    };

    assert_eq!(read(state), value);
    let _verification = MemoVerification::enter();
    for _ in 0..128 {
        assert_eq!(read(state), value);
    }
    let child = state.clone();
    child.memo_epoch.renew_after(
        state.memo_epoch.characteristics(),
        Change::Objects(ChangedObjects::new()),
    );
    for _ in 0..128 {
        assert_eq!(read(&child), value);
    }
    child
        .memo_epoch
        .renew_after(child.memo_epoch.characteristics(), Change::Cursor);
    for _ in 0..128 {
        assert_eq!(read(&child), value);
    }
    assert_eq!(derivations, 4);
}

#[test]
#[should_panic(expected = "stale test controller memo")]
fn checked_derivation_refuses_a_stale_inherited_answer() {
    let match_id = vizier_core::MatchId([11; 16]);
    let rng = vizier_core::DeterministicRng::new(match_id, [12; 32], 0).snapshot();
    let state = MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).unwrap();
    let state = &state;
    state.memo_epoch.renew();
    let object = ObjectId::from_parts(0, 1);
    let checked = MemoVerification::enter();
    derive::<Controller>(state, object, "test controller", || {
        Ok((Some(PlayerId(1)), None))
    })
    .unwrap();
    let child = state.clone();
    child.memo_epoch.renew_after(
        state.memo_epoch.characteristics(),
        Change::Objects(ChangedObjects::new()),
    );
    derive::<Controller>(&child, object, "test controller", || {
        Ok((Some(PlayerId(2)), None))
    })
    .unwrap();
    drop(checked);
}

#[test]
fn skipping_empty_layers_keeps_forks_and_object_exclusions_separate() {
    let mut memos = Memos::default();
    let changed = ObjectId::from_parts(0, 1);
    let other = ObjectId::from_parts(0, 2);
    let answer: Controller = (Some(PlayerId(1)), None);
    memos.keep(1, changed, answer, Reads::Isolated);
    memos.keep(1, other, answer, Reads::Isolated);
    memos.inherit(2, 1, Change::Objects(ChangedObjects::new()));
    memos.inherit(3, 2, Change::Objects(smallvec::smallvec![changed]));
    assert_eq!(memos.get(3).unwrap().depth, 1);
    memos.inherit(4, 3, Change::Objects(ChangedObjects::new()));
    memos.inherit(5, 2, Change::Objects(ChangedObjects::new()));
    memos.flatten(4);
    assert_eq!(memos.find::<Controller>(4, changed), None);
    assert_eq!(memos.find::<Controller>(4, other), Some(answer));
    assert_eq!(memos.find::<Controller>(5, changed), Some(answer));
    assert_eq!(memos.find::<Controller>(2, changed), Some(answer));
}
