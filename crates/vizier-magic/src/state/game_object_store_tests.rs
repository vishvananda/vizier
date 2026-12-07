use super::*;

#[test]
fn object_payloads_follow_incarnations_without_cross_game_lookup() {
    let (mut state, objects) = crate::state::event_tests::state_with_damage_sources();
    let initial = state.clone();
    let parent = state.active_flow_address();
    let parent_object = state.objects().get(objects[0]).unwrap().clone();
    let mut batches = Vec::new();
    let (begin, child) = child_events(&state);
    apply_recorded(&mut state, &mut batches, begin);
    assert_eq!(state.active_objects().count(), 0);
    let moved = move_card(&state, objects[1], child);
    let child_object = moved.transitions[0].successors[0].object.id;
    let batch = events(&state, vec![MagicEventKind::ZoneChanged(moved)]);
    let before = state.clone();
    let invalid = failed_after(&state, batch.clone());
    assert!(apply_committed_batch(&mut state, &invalid).is_err());
    assert_eq!(state, before);
    state.validate().unwrap();
    apply_recorded(&mut state, &mut batches, batch);
    assert_eq!(
        state.active_objects().map(|(id, _)| id).collect::<Vec<_>>(),
        vec![child_object]
    );
    assert!(state.active_object(objects[0]).is_none());
    assert!(
        state
            .flow_context(parent)
            .unwrap()
            .object(child_object)
            .is_none()
    );
    assert!(
        state
            .flow_context(child)
            .unwrap()
            .object(objects[0])
            .is_none()
    );
    assert!(
        !state.objects().contains(objects[1]),
        "prior incarnation is retired"
    );
    assert_eq!(state.objects().get(objects[0]), Some(&parent_object));
    assert_flat_restore(&state);
    assert_object_flat_hash(&state);
    let returned = move_card(&state, child_object, parent);
    let returned_object = returned.transitions[0].successors[0].object.id;
    let batch = events(&state, vec![MagicEventKind::ZoneChanged(returned)]);
    apply_recorded(&mut state, &mut batches, batch);
    assert_eq!(state.objects_in_game(child.game).count(), 0);
    assert!(
        state
            .instances
            .runtime(child.game)
            .unwrap()
            .objects
            .is_empty()
    );
    assert!(
        state
            .flow_context(child)
            .unwrap()
            .object(returned_object)
            .is_none()
    );
    assert_eq!(
        state
            .flow_context(parent)
            .unwrap()
            .object(returned_object)
            .unwrap()
            .game,
        parent.game
    );
    assert_eq!(state.objects().get(objects[0]), Some(&parent_object));
    let mut components = vizier_core::DenseArena::clone(&initial.components);
    for (_, component) in components.iter_mut() {
        if component.current_object == Some(objects[1]) {
            component.current_object = Some(returned_object);
        }
    }
    assert_eq!(
        *state.components, components,
        "only the incarnation binding changes"
    );
    assert_flat_restore(&state);
    assert_object_flat_hash(&state);
    let mut replay = initial;
    for batch in &batches {
        apply_committed_batch(&mut replay, batch).unwrap();
    }
    assert_eq!(replay, state);
    state
        .object_directory
        .get_mut(returned_object)
        .unwrap()
        .position = usize::MAX;
    assert!(
        state
            .flow_context(parent)
            .unwrap()
            .object(returned_object)
            .is_none()
    );
    assert_eq!(
        state.validate(),
        Err(StateValidationError::InvalidObjectReference)
    );
}

fn failed_after(state: &MagicState, mut batch: Vec<CommittedEvent>) -> Vec<CommittedEvent> {
    let mut failure = events(
        state,
        vec![MagicEventKind::LifeChanged {
            game: state.root_game,
            player: PlayerId(1),
            before: 999_i64.into(),
            after: 0_i64.into(),
        }],
    )
    .remove(0);
    failure.sequence = EventSeq(batch.last().unwrap().sequence.0 + 1);
    batch.push(failure);
    batch
}

fn assert_object_flat_hash(state: &MagicState) {
    let flat =
        GenerationalArena::<vizier_core::ObjectKey, _>::from_snapshot(state.objects().snapshot())
            .unwrap();
    let mut old = vizier_core::CanonicalHasher::new(b"object-storage-proof");
    let mut new = vizier_core::CanonicalHasher::new(b"object-storage-proof");
    crate::state::hash::hash_generational_arena(
        &mut old,
        &flat,
        crate::state::hash_entity::hash_object,
    );
    crate::state::hash::hash_generational_slots(
        &mut new,
        state.objects().slots(),
        state.object_directory.free_stack(),
        crate::state::hash_entity::hash_object,
    );
    assert_eq!(old.finish(), new.finish());
}
