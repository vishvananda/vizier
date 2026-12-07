use super::*;
use crate::state::{CastMethod, ObjectReference};

#[test]
fn copying_a_permanent_spell_resolves_under_the_selected_controller() {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000006924","name":"Stack Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#).unwrap();
    let definition = pack.id_for_name("Stack Bear").unwrap();
    let mut source = MagicEngine::new_puzzle(
        MatchId([94; 16]),
        [95; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Hand,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let hand = source.objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        source.submit(meta(&source), MagicCommand::CastSpell { object: hand }),
        MagicOutcome::Committed(_)
    ));
    let spell = source.stack_objects()[0];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::CopyStackSpell {
                object: spell,
                controller: PlayerId(2),
            }],
        )
        .unwrap();
    let mut fork = draft.fork(1, MatchId([96; 16])).unwrap();
    let mut restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    for _ in 0..2 {
        pass(&mut fork);
        pass(&mut restored);
    }
    let permanents = fork.objects_in(fork.location(ZoneKind::Battlefield, None));
    assert_eq!(permanents.len(), 1);
    let permanent = fork.state.active_object(permanents[0]).unwrap();
    let ObjectRole::Permanent(payload) = &permanent.role else {
        panic!("permanent")
    };
    assert_eq!(payload.base_controller, PlayerId(2));
    assert!(
        permanent
            .representation
            .card_like()
            .unwrap()
            .components()
            .is_empty()
    );
    assert_eq!(fork.stack_objects(), [spell]);
    assert_eq!(fork.state, restored.state);
    for _ in 0..2 {
        pass(&mut fork);
    }
    assert_eq!(
        fork.objects_in(fork.location(ZoneKind::Battlefield, None))
            .len(),
        2
    );
}

#[test]
fn copying_a_targeted_spell_retains_choices_and_resolves_after_restore() {
    let mut source = stack_position();
    pass(&mut source);
    let original = source.serialization_record();
    let spell = source.stack_objects()[0];
    let ObjectRole::Spell(payload) = &source.state.active_object(spell).unwrap().role else {
        panic!("spell")
    };
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::CopyStackSpell {
                object: spell,
                controller: PlayerId(2),
            }],
        )
        .unwrap();
    let copied = *draft.engine().stack_objects().last().unwrap();
    assert_ne!(copied, spell);
    let ObjectRole::Spell(copy) = &draft.engine().state.active_object(copied).unwrap().role else {
        panic!("copy")
    };
    assert_eq!(copy.choices, payload.choices);
    assert_eq!(copy.program, payload.program);
    assert_eq!(copy.controller, PlayerId(2));
    assert_eq!(copy.cast_via, CastMethod::Copy);
    assert!(copy.payment.payments.is_empty());
    assert_eq!(draft.engine().state.components, source.state.components);
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            draft.engine().player(player).unwrap().turn_usage,
            source.player(player).unwrap().turn_usage
        );
    }
    assert!(matches!(&draft.engine().active_flow().priority,
        PriorityState::Window {holder, started_with, passed, ..}
        if *holder == PlayerId(2) && holder == started_with && passed.is_empty()));
    let mut fork = draft.fork(1, MatchId([91; 16])).unwrap();
    let mut restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    for _ in 0..4 {
        pass(&mut fork);
        pass(&mut restored);
    }
    // Copy retains Player A as its target despite being controlled by Player B.
    // Then the original counterspell counters the original life spell.
    assert_eq!(fork.player(PlayerId(1)).unwrap().life, 23_i64.into());
    assert_eq!(fork.player(PlayerId(2)).unwrap().life, 20_i64.into());
    assert!(fork.stack_objects().is_empty());
    assert_eq!(fork.state, restored.state);
    assert_eq!(
        MagicEngine::production_replay(fork.initial_state().clone(), fork.batches()).unwrap(),
        fork.state
    );
    assert_eq!(source.serialization_record(), original);
}

#[test]
fn copying_a_counterspell_keeps_its_stack_target_not_the_original_spell() {
    let source = stack_position();
    let original = source.stack_objects();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::CopyStackSpell {
                object: original[1],
                controller: PlayerId(1),
            }],
        )
        .unwrap();
    let copy = *draft.engine().stack_objects().last().unwrap();
    let mut fork = draft.fork(1, MatchId([92; 16])).unwrap();
    pass(&mut fork);
    pass(&mut fork);
    assert_eq!(fork.stack_objects(), [original[1]]);
    assert!(fork.state.active_object(copy).is_none());
    pass(&mut fork);
    pass(&mut fork);
    assert!(fork.stack_objects().is_empty());
    assert_eq!(fork.player(PlayerId(1)).unwrap().life, 20_i64.into());
}

#[test]
fn copy_of_a_copy_survives_retiring_both_sources_and_keeps_last_known_history() {
    let source = stack_position();
    let original = source.stack_objects();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::CopyStackSpell {
                object: original[0],
                controller: PlayerId(1),
            }],
        )
        .unwrap();
    let first = *draft.engine().stack_objects().last().unwrap();
    draft
        .apply(
            1,
            &[
                PositionEdit::CopyStackSpell {
                    object: first,
                    controller: PlayerId(2),
                },
                PositionEdit::RemoveStack { object: first },
                PositionEdit::RemoveStack {
                    object: original[0],
                },
            ],
        )
        .unwrap();
    let second = *draft.engine().stack_objects().last().unwrap();
    let card = draft
        .engine()
        .state
        .active_object(second)
        .unwrap()
        .representation
        .card_like()
        .unwrap();
    assert!(matches!(
        card.copy.as_ref().unwrap().copied_from,
        ObjectReference::LastKnown(_)
    ));
    let mut fork = draft.fork(2, MatchId([93; 16])).unwrap();
    let mut restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    for _ in 0..4 {
        pass(&mut fork);
        pass(&mut restored);
    }
    assert!(fork.stack_objects().is_empty());
    assert_eq!(fork.player(PlayerId(1)).unwrap().life, 23_i64.into());
    assert_eq!(fork.state, restored.state);
}

#[test]
fn invalid_spell_copy_rolls_back_prior_edits_and_rejects_stale_revisions() {
    let source = engine();
    let hand = source.objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    for object in [hand, ObjectId::from_parts(u32::MAX, 1)] {
        let mut draft = source.begin_position_edit().unwrap();
        let before = draft.engine().serialization_record();
        assert!(
            draft
                .apply(
                    0,
                    &[
                        PositionEdit::Life {
                            player: PlayerId(1),
                            value: 5_i64.into()
                        },
                        PositionEdit::CopyStackSpell {
                            object,
                            controller: PlayerId(1)
                        },
                    ]
                )
                .is_err()
        );
        assert_eq!(draft.revision(), 0);
        assert_eq!(draft.engine().serialization_record(), before);
    }
    let source = stack_position();
    let mut draft = source.begin_position_edit().unwrap();
    let edit = PositionEdit::CopyStackSpell {
        object: source.stack_objects()[0],
        controller: PlayerId(99),
    };
    assert_eq!(
        draft.apply(0, &[edit]),
        Err(PositionEditError::MissingPlayer)
    );
    let edit = PositionEdit::CopyStackSpell {
        object: source.stack_objects()[0],
        controller: PlayerId(1),
    };
    assert_eq!(
        draft.apply(1, &[edit]),
        Err(PositionEditError::StaleRevision)
    );
    assert_eq!(draft.revision(), 0);
}
