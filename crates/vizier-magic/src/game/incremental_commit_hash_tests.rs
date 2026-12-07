use super::*;

#[test]
fn incremental_commit_hash_survives_forks_restore_and_work_slices() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let mountain = pack.id_for_oracle(MOUNTAIN).unwrap();
    let mut checked = MagicEngine::new_with_opening_hands(
        MatchId(*b"incremental-live"),
        [17; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![mountain; 60]),
            (PlayerId(2), vec![mountain; 60]),
        ],
        1,
    )
    .unwrap();
    let mut production = checked.clone();
    production.set_execution_mode(ExecutionMode::Production);
    production.set_work_budget(1).unwrap();
    checked.set_work_budget(1).unwrap();
    let mut command = 1;
    play_land(&mut checked, PlayerId(1), &mut command, MOUNTAIN);
    command = 1;
    play_land(&mut production, PlayerId(1), &mut command, MOUNTAIN);
    assert_eq!(
        production.serialization_record(),
        checked.serialization_record()
    );

    let parent = production.clone();
    let parent_hash = parent.state.canonical_hash();
    for _ in 0..3 {
        let mut checked_command = command;
        advance_to_next_turn(&mut checked, &mut checked_command);
        advance_to_next_turn(&mut production, &mut command);
        assert_eq!(command, checked_command);
        assert_eq!(
            production.serialization_record(),
            checked.serialization_record()
        );
        assert_eq!(
            production.batches.last().unwrap().state_hash,
            production.state.canonical_hash()
        );
    }
    assert_eq!(parent.state.canonical_hash(), parent_hash);
    assert_eq!(
        parent.committed_hash.as_ref().unwrap().hash.root(),
        parent_hash
    );

    let mut edited = parent.clone();
    let land = object_in(&edited, None, ZoneKind::Battlefield, MOUNTAIN);
    let ObjectRole::Permanent(permanent) =
        &mut edited.state.objects_mut().get_mut(land).unwrap().role
    else {
        panic!("land permanent");
    };
    permanent.tapped = true;
    let edit_meta = meta(&edited, PlayerId(1), 1000);
    assert!(matches!(
        edited.submit(edit_meta, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(
        edited.batches.last().unwrap().state_hash,
        edited.state.canonical_hash()
    );

    let mut restored =
        MagicEngine::from_serialization_record(pack, production.serialization_record()).unwrap();
    restored.set_execution_mode(ExecutionMode::Production);
    assert!(restored.committed_hash.is_none());
    let mut restored_command = command;
    advance_to_next_turn(&mut production, &mut command);
    advance_to_next_turn(&mut restored, &mut restored_command);
    assert_eq!(
        production.serialization_record(),
        restored.serialization_record()
    );
    assert_eq!(
        restored.batches.last().unwrap().state_hash,
        restored.state.canonical_hash()
    );
}
