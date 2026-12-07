use super::*;

fn prefix() -> PositionEdit {
    PositionEdit::Life {
        player: PlayerId(1),
        value: 19.into(),
    }
}
fn recorded(source: &MagicEngine) -> (EditorRecordedAction, PositionDraft) {
    let mut draft = source.begin_position_edit().unwrap();
    draft.apply(0, &[prefix()]).unwrap();
    let mut action = draft.begin_action(1).unwrap();
    targeted(&mut action, "Prodigal Sorcerer");
    let record = action.record().unwrap();
    draft.accept_action(action).unwrap();
    (record, draft)
}

#[test]
fn mixed_action_and_setup_history_rebuilds_exactly_and_restores_for_resolution() {
    let source = source();
    let original = source.serialization_record();
    let (record, mut expected) = recorded(&source);
    let suffix = PositionEdit::Life {
        player: PlayerId(1),
        value: 17.into(),
    };
    expected.apply(2, std::slice::from_ref(&suffix)).unwrap();
    let history = vec![prefix(), PositionEdit::PlayAction(record), suffix];
    let mut rebuilt = source.begin_position_edit().unwrap();
    rebuilt.apply(0, &history).unwrap();
    assert_eq!(
        rebuilt.engine().serialization_record(),
        expected.engine().serialization_record()
    );
    let mut undone = source.begin_position_edit().unwrap();
    undone.apply(0, &history[..1]).unwrap();
    assert!(undone.engine().stack_objects().is_empty());
    undone.apply(1, &history[1..]).unwrap();
    assert_eq!(
        undone.engine().serialization_record(),
        rebuilt.engine().serialization_record()
    );
    let fork = rebuilt.fork(1, MatchId([124; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    let resolved = resolve(fork);
    assert_eq!(resolved.state, resolve(restored).state);
    assert_eq!(resolved.player(PlayerId(2)).unwrap().life.get(), 19);
    assert_eq!(source.serialization_record(), original);
}

#[test]
fn altered_truncated_and_overlong_records_roll_back_the_entire_batch() {
    let source = source();
    let (valid, _) = recorded(&source);
    let mut cases = Vec::new();
    let mut record = valid.clone();
    record.source_hash.0[0] ^= 1;
    cases.push(record);
    let mut record = valid.clone();
    record.result_hash.0[0] ^= 1;
    cases.push(record);
    let mut record = valid.clone();
    record.commands.pop();
    cases.push(record);
    let mut record = valid.clone();
    record.commands.clear();
    cases.push(record);
    let mut record = valid.clone();
    record.commands[0].0.player = PlayerId(2);
    cases.push(record);
    let mut record = valid.clone();
    record.commands[0].0.base_revision.0 += 1;
    cases.push(record);
    let mut record = valid.clone();
    record
        .commands
        .push((record.commands[0].0, MagicCommand::PassPriority));
    cases.push(record);
    let mut record = valid;
    record.commands.resize(257, record.commands[0].clone());
    cases.push(record);
    for record in cases {
        let mut draft = source.begin_position_edit().unwrap();
        let before = draft.engine().serialization_record();
        assert!(
            draft
                .apply(0, &[prefix(), PositionEdit::PlayAction(record)])
                .is_err()
        );
        assert_eq!(draft.engine().serialization_record(), before);
        assert_eq!(draft.revision(), 0);
    }
}

#[test]
fn a_later_failure_rolls_back_an_already_replayed_action() {
    let source = source();
    let (record, _) = recorded(&source);
    let mut draft = source.begin_position_edit().unwrap();
    let before = draft.engine().serialization_record();
    assert_eq!(
        draft.apply(
            0,
            &[
                prefix(),
                PositionEdit::PlayAction(record),
                PositionEdit::Life {
                    player: PlayerId(77),
                    value: 1.into()
                }
            ]
        ),
        Err(PositionEditError::MissingPlayer)
    );
    assert_eq!(draft.engine().serialization_record(), before);
    assert_eq!(draft.revision(), 0);
}

#[test]
fn unstarted_pending_and_cancelled_actions_cannot_be_recorded() {
    let source = source();
    let draft = source.begin_position_edit().unwrap();
    let mut action = draft.begin_action(0).unwrap();
    assert_eq!(action.record(), Err(PositionEditError::UnsafeBoundary));
    let MagicOutcome::Suspended(choice) = activate(&mut action, "Prodigal Sorcerer") else {
        panic!("targets");
    };
    assert_eq!(action.record(), Err(PositionEditError::UnsafeBoundary));
    let _ = action
        .submit(
            meta(action.engine()),
            MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
            },
        )
        .unwrap();
    assert_eq!(action.record(), Err(PositionEditError::UnsafeBoundary));
}

#[test]
fn transcript_work_is_bounded_across_the_whole_batch_and_undealt_setups_refuse_actions() {
    let source = source();
    let (record, _) = recorded(&source);
    let mut draft = source.begin_position_edit().unwrap();
    let before = draft.engine().serialization_record();
    assert_eq!(
        draft.apply(0, &vec![PositionEdit::PlayAction(record.clone()); 129]),
        Err(PositionEditError::Bounds)
    );
    assert_eq!(draft.engine().serialization_record(), before);
    let mut setup = PositionSetup::new(
        MatchId([125; 16]),
        [126; 32],
        source.pack.clone(),
        crate::PinnedMatchDecks {
            main: [(PlayerId(1), vec![]), (PlayerId(2), vec![])],
            sideboards: [(PlayerId(1), vec![]), (PlayerId(2), vec![])],
        },
    )
    .unwrap();
    assert_eq!(
        setup.apply(0, &[PositionEdit::PlayAction(record)]),
        Err(PositionEditError::SetupContinuationRequired)
    );
    assert_eq!(setup.revision(), 0);
}

#[test]
fn recorded_actions_preserve_the_accumulated_setup_work_budget() {
    let source = source();
    let draft = source.begin_position_edit().unwrap();
    let mut setup = SemanticSetup::new(draft.engine().clone()).unwrap();
    setup
        .reserve_timestamps(crate::game::semantic_setup::MAX_SEMANTIC_SETUP_EVENTS)
        .unwrap();
    let draft = setup.engine().begin_position_edit().unwrap();
    let mut action = draft.begin_action(0).unwrap();
    targeted(&mut action, "Prodigal Sorcerer");
    let record = action.record().unwrap();
    assert_eq!(
        super::super::super::action::apply_record(&mut setup, &record),
        Err(PositionEditError::InvalidPosition)
    );
    assert!(
        setup.stage(vec![]).is_err(),
        "a failed continuation poisons the setup"
    );
}
