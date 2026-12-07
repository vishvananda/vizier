use super::*;
use crate::state::{OpeningHandStatus, PhaseKind};
use crate::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome};
use crate::{EditorSetupStart, PinnedMatchDecks, PositionSetup, VisibleActionKind};
use vizier_core::{ActorId, ClientCommandId};

fn setup(count: usize) -> PositionSetup {
    let pack = engine().pack.clone();
    let definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009971")
        .unwrap();
    PositionSetup::new(
        MatchId([31; 16]),
        [32; 32],
        pack,
        PinnedMatchDecks {
            main: [
                (PlayerId(1), vec![definition; count]),
                (PlayerId(2), vec![definition; count]),
            ],
            sideboards: [(PlayerId(1), vec![]), (PlayerId(2), vec![])],
        },
    )
    .unwrap()
}
fn position(player: u32) -> EditorSetupStart {
    EditorSetupStart::Position {
        player: PlayerId(player),
        boundary: EditorTurnBoundary::PrecombatMain,
    }
}
fn hand(engine: &MagicEngine, player: u32) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(player))))
        .to_vec()
}
fn restore(engine: &MagicEngine) -> MagicEngine {
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    restored
}

#[test]
fn blank_setup_is_undealt_and_can_start_an_authored_first_turn() {
    let setup = setup(0);
    let source = setup.engine().serialization_record();
    assert!(setup.engine().state.active_objects().next().is_none());
    assert_eq!(setup.engine().state.rng, setup.engine().initial_state().rng);
    assert_eq!(
        setup.engine().active_flow().priority,
        PriorityState::Unavailable
    );
    for player in [PlayerId(1), PlayerId(2)] {
        let opening = setup.engine().player(player).unwrap().opening_hand;
        assert_eq!(
            (
                opening.status,
                opening.starting_size,
                opening.mulligans_taken
            ),
            (OpeningHandStatus::Deciding, 7, 0)
        );
    }
    assert!(setup.engine().begin_position_edit().is_err());
    assert!(matches!(
        setup.validate(
            0,
            EditorSetupStart::OpeningHands {
                player: PlayerId(1),
                shuffle: false
            }
        ),
        Err(PositionEditError::SetupShortLibrary)
    ));
    let preview = setup.validate(0, position(2)).unwrap();
    let fork = setup.fork(0, MatchId([33; 16]), position(2)).unwrap();
    for engine in [&preview, &fork] {
        assert_eq!(engine.active_flow().turn.ordinal, 1);
        assert_eq!(engine.active_flow().turn.player.active(), Some(PlayerId(2)));
        assert_eq!(engine.active_flow().turn.phase, PhaseKind::PrecombatMain);
        assert!(matches!(
            engine.active_flow().priority,
            PriorityState::Window {
                holder: PlayerId(2),
                ..
            }
        ));
        assert!(engine.state.active_objects().next().is_none());
        engine.state.validate().unwrap();
    }
    restore(&fork);
    assert_eq!(setup.engine().serialization_record(), source);
}

#[test]
fn ordered_opening_deals_exact_tops_and_resumes_normal_mulligans_after_restore() {
    let setup = setup(10);
    let before = setup.engine().serialization_record();
    let top_components = [1, 2].map(|id| {
        setup.engine().objects_in(
            setup
                .engine()
                .location(ZoneKind::Library, Some(PlayerId(id))),
        )[3..]
            .iter()
            .map(|object| {
                setup
                    .engine()
                    .state
                    .active_object(*object)
                    .unwrap()
                    .representation
                    .card_like()
                    .unwrap()
                    .components()[0]
            })
            .collect::<Vec<_>>()
    });
    let mut fork = setup
        .fork(
            0,
            MatchId([34; 16]),
            EditorSetupStart::OpeningHands {
                player: PlayerId(2),
                shuffle: false,
            },
        )
        .unwrap();
    for (index, player) in [1, 2].into_iter().enumerate() {
        assert_eq!(hand(&fork, player).len(), 7);
        let components = hand(&fork, player)
            .iter()
            .map(|object| {
                fork.state
                    .active_object(*object)
                    .unwrap()
                    .representation
                    .card_like()
                    .unwrap()
                    .components()[0]
            })
            .collect::<Vec<_>>();
        assert_eq!(components, top_components[index]);
        assert_eq!(
            fork.player(PlayerId(player)).unwrap().opening_hand.status,
            OpeningHandStatus::Deciding
        );
    }
    fork = restore(&fork);
    assert_eq!(crate::game::mulligan::next_player(&fork), Some(PlayerId(2)));
    assert!(
        fork.project(PlayerId(2))
            .actions
            .iter()
            .any(|action| action.kind == VisibleActionKind::Mulligan)
    );
    for (index, player) in [2, 1].into_iter().enumerate() {
        let result = fork.submit(
            MagicCommandMeta {
                match_id: fork.match_id(),
                command_id: ClientCommandId(index as u64 + 100),
                actor: ActorId(u64::from(player)),
                player: PlayerId(player),
                base_revision: fork.state.revision,
                origin: CommandOrigin::Player,
            },
            MagicCommand::KeepOpeningHand,
        );
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    assert_eq!(fork.active_flow().turn.player.active(), Some(PlayerId(2)));
    assert!(matches!(
        fork.active_flow().priority,
        PriorityState::Window { .. }
    ));
    assert_eq!(hand(&fork, 2).len(), 7);
    restore(&fork);
    assert_eq!(setup.engine().serialization_record(), before);
}

#[test]
fn setup_edits_are_atomic_and_authored_hands_require_position_continuation() {
    let mut setup = setup(8);
    let card = setup.engine().objects_in(
        setup
            .engine()
            .location(ZoneKind::Library, Some(PlayerId(1))),
    )[7];
    setup
        .apply(
            0,
            &[PositionEdit::Move {
                object: card,
                destination: EditorZone::Hand(PlayerId(1)),
                placement: RegionPlacement::Top,
            }],
        )
        .unwrap();
    let authored = setup.engine().serialization_record();
    assert_eq!(
        setup.apply(
            0,
            &[PositionEdit::Life {
                player: PlayerId(1),
                value: 11.into()
            }]
        ),
        Err(PositionEditError::StaleRevision)
    );
    assert_eq!(
        setup.apply(
            1,
            &[
                PositionEdit::Life {
                    player: PlayerId(1),
                    value: 11.into()
                },
                PositionEdit::Turn {
                    player: PlayerId(1),
                    boundary: EditorTurnBoundary::End,
                    history: EditorTurnHistory::RetainCurrent,
                }
            ]
        ),
        Err(PositionEditError::SetupContinuationRequired)
    );
    assert!(matches!(
        setup.validate(
            1,
            EditorSetupStart::OpeningHands {
                player: PlayerId(1),
                shuffle: true
            }
        ),
        Err(PositionEditError::SetupHandNotEmpty)
    ));
    assert_eq!(setup.engine().serialization_record(), authored);
    let fork = setup.fork(1, MatchId([35; 16]), position(1)).unwrap();
    assert_eq!(hand(&fork, 1).len(), 1);
    assert!(hand(&fork, 2).is_empty());
    assert_eq!(
        fork.player(PlayerId(1)).unwrap().opening_hand.status,
        OpeningHandStatus::Kept
    );
    restore(&fork);
}

#[test]
fn shuffled_start_is_repeatable_and_does_not_consume_the_setup_rng() {
    let setup = setup(40);
    let before = setup.engine().serialization_record();
    let start = EditorSetupStart::OpeningHands {
        player: PlayerId(1),
        shuffle: true,
    };
    let a = setup.validate(0, start).unwrap();
    let b = setup.validate(0, start).unwrap();
    assert_eq!(a.serialization_record(), b.serialization_record());
    assert_ne!(a.state.rng, setup.engine().state.rng);
    assert_eq!(setup.engine().serialization_record(), before);
    let a = setup.fork(0, MatchId([36; 16]), start).unwrap();
    let b = setup.fork(0, MatchId([36; 16]), start).unwrap();
    assert_eq!(a.serialization_record(), b.serialization_record());
    restore(&a);
    assert!(matches!(
        setup.validate(1, start),
        Err(PositionEditError::StaleRevision)
    ));
    assert!(matches!(
        setup.fork(0, MatchId([31; 16]), start),
        Err(PositionEditError::InvalidFork)
    ));
    assert!(matches!(
        setup.validate(0, position(99)),
        Err(PositionEditError::MissingPlayer)
    ));
}
