use super::*;

#[test]
fn outside_pool_edits_preserve_components_source_and_checkpoint() {
    let source = engine();
    let before = source.serialization_record();
    let definition = source.pack.id_for_name("Editor Bear").unwrap();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::Sideboard {
                player: PlayerId(1),
                cards: vec![EditorSideboardCard::Add(definition); 2],
            }],
        )
        .unwrap();
    let initial = draft
        .engine()
        .player(PlayerId(1))
        .unwrap()
        .outside_game
        .clone();
    let retained = draft
        .engine()
        .state
        .components
        .get(initial[1])
        .unwrap()
        .clone();
    draft
        .apply(
            1,
            &[PositionEdit::Sideboard {
                player: PlayerId(1),
                cards: vec![
                    EditorSideboardCard::Keep(initial[1]),
                    EditorSideboardCard::Add(definition),
                ],
            }],
        )
        .unwrap();
    let pool = &draft.engine().player(PlayerId(1)).unwrap().outside_game;
    assert_eq!(pool.len(), 2);
    assert_eq!(pool[0], initial[1]);
    assert_ne!(pool[1], initial[0]);
    assert_eq!(
        draft.engine().state.components.get(initial[1]).unwrap(),
        &retained
    );
    assert!(draft.engine().state.components.get(initial[0]).is_some());
    assert_eq!(
        draft.engine().state.active_objects().count(),
        source.state.active_objects().count()
    );
    assert_eq!(source.serialization_record(), before);
    let fork = draft.fork(2, MatchId([42; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    assert_eq!(restored.serialization_record(), fork.serialization_record());
    assert_eq!(restored.player(PlayerId(1)).unwrap().outside_game, *pool);
    restored.state.validate().unwrap();
}

#[test]
fn sideboard_refuses_other_players_live_cards_duplicates_and_invalid_definitions_atomically() {
    let source = engine();
    let definition = source.pack.id_for_name("Editor Bear").unwrap();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::Sideboard {
                player: PlayerId(2),
                cards: vec![EditorSideboardCard::Add(definition)],
            }],
        )
        .unwrap();
    let opponent = draft.engine().player(PlayerId(2)).unwrap().outside_game[0];
    let live = source
        .state
        .active_objects()
        .next()
        .unwrap()
        .1
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    let before = draft.engine().serialization_record();
    for (player, cards, error) in [
        (
            PlayerId(1),
            vec![EditorSideboardCard::Keep(opponent)],
            PositionEditError::InvalidSideboard,
        ),
        (
            PlayerId(1),
            vec![EditorSideboardCard::Keep(live)],
            PositionEditError::InvalidSideboard,
        ),
        (
            PlayerId(2),
            vec![EditorSideboardCard::Keep(opponent); 2],
            PositionEditError::InvalidSideboard,
        ),
        (
            PlayerId(1),
            vec![EditorSideboardCard::Add(DefinitionId::from_index(u32::MAX))],
            PositionEditError::MissingDefinition,
        ),
        (PlayerId(9), vec![], PositionEditError::MissingPlayer),
        (
            PlayerId(1),
            vec![EditorSideboardCard::Add(definition); 501],
            PositionEditError::Bounds,
        ),
    ] {
        assert_eq!(
            draft.apply(
                1,
                &[
                    PositionEdit::Life {
                        player: PlayerId(1),
                        value: 11_i64.into()
                    },
                    PositionEdit::Sideboard { player, cards },
                ]
            ),
            Err(error)
        );
        assert_eq!(draft.revision(), 1);
        assert_eq!(draft.engine().serialization_record(), before);
    }
}
