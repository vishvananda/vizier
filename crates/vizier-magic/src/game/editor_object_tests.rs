use super::*;
use vizier_content_magic::CounterKind;

fn permanent_draft() -> (MagicEngine, PositionDraft, ObjectId) {
    let mut source = engine();
    source.set_execution_mode(crate::ExecutionMode::Production);
    let card = source.objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::Move {
                object: card,
                destination: EditorZone::Battlefield,
                placement: RegionPlacement::Top,
            }],
        )
        .unwrap();
    let object = draft
        .engine()
        .objects_in(draft.engine().location(ZoneKind::Battlefield, None))[0];
    (source, draft, object)
}

#[test]
fn object_counters_and_damage_settle_only_when_played_and_preserve_physical_identity() {
    let (source, mut draft, object) = permanent_draft();
    let original = source.serialization_record();
    let physical = draft
        .engine()
        .state
        .active_object(object)
        .unwrap()
        .representation
        .clone();
    draft
        .apply(
            1,
            &[
                PositionEdit::ObjectCounter {
                    object,
                    counter: CounterKind::PlusOnePlusOne,
                    value: 2_i64.into(),
                },
                PositionEdit::MarkedDamage {
                    object,
                    value: 3_i64.into(),
                },
            ],
        )
        .unwrap();
    let viable = draft.validate(2).unwrap();
    assert!(viable.state.active_object(object).is_some());
    let current = viable.current_characteristics(object).unwrap();
    assert_eq!(current.power, Some(4_i64.into()));
    assert_eq!(current.toughness, Some(4_i64.into()));
    draft
        .apply(
            2,
            &[PositionEdit::MarkedDamage {
                object,
                value: 4_i64.into(),
            }],
        )
        .unwrap();
    assert!(draft.engine().state.active_object(object).is_some());
    let normalized = draft.validate(3).unwrap();
    assert!(normalized.state.active_object(object).is_none());
    let grave =
        normalized.objects_in(normalized.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    assert_eq!(
        normalized
            .state
            .active_object(grave)
            .unwrap()
            .representation,
        physical
    );
    assert!(
        normalized
            .state
            .active_object(grave)
            .unwrap()
            .counters
            .is_empty()
    );
    let fork = draft.fork(3, MatchId([21; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    assert_eq!(restored.serialization_record(), fork.serialization_record());
    assert_eq!(source.serialization_record(), original);
}

#[test]
fn every_counter_uses_its_typed_identity_and_zero_removes_it() {
    let (_, mut draft, object) = permanent_draft();
    for (index, counter) in CounterKind::ALL.iter().enumerate() {
        let revision = 1 + u64::try_from(index).unwrap() * 2;
        draft
            .apply(
                revision,
                &[PositionEdit::ObjectCounter {
                    object,
                    counter: *counter,
                    value: 7_i64.into(),
                }],
            )
            .unwrap();
        assert_eq!(
            draft.engine().state.active_object(object).unwrap().counters
                [&crate::counter_kind_id(*counter)],
            7_i64.into()
        );
        draft
            .apply(
                revision + 1,
                &[PositionEdit::ObjectCounter {
                    object,
                    counter: *counter,
                    value: GameInt::ZERO,
                }],
            )
            .unwrap();
        assert!(
            draft
                .engine()
                .state
                .active_object(object)
                .unwrap()
                .counters
                .is_empty()
        );
    }
}

#[test]
fn player_poison_and_large_counter_values_are_native_facts_without_damage_events() {
    let source = engine();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[
                PositionEdit::PlayerCounter {
                    player: PlayerId(1),
                    counter: CounterKind::Charge,
                    value: i64::MAX.into(),
                },
                PositionEdit::PlayerCounter {
                    player: PlayerId(2),
                    counter: CounterKind::Poison,
                    value: 10_i64.into(),
                },
            ],
        )
        .unwrap();
    assert_eq!(
        draft.engine().player(PlayerId(1)).unwrap().counters
            [&crate::counter_kind_id(CounterKind::Charge)],
        i64::MAX.into()
    );
    assert!(matches!(
        draft.engine().state.status(),
        crate::state::MatchStatus::InProgress
    ));
    let normalized = draft.validate(1).unwrap();
    assert!(matches!(
        normalized.state.status(),
        crate::state::MatchStatus::Ended { .. }
    ));
    assert!(source.player(PlayerId(2)).unwrap().counters.is_empty());
}

#[test]
fn changing_private_zone_owner_moves_the_same_component_and_changes_future_destinations() {
    for zone in [ZoneKind::Hand, ZoneKind::Library] {
        let source = engine();
        let original = source.serialization_record();
        let card = source.objects_in(source.location(zone, Some(PlayerId(1))))[0];
        let component = source
            .state
            .active_object(card)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .components()[0];
        let mut draft = source.begin_position_edit().unwrap();
        draft
            .apply(
                0,
                &[PositionEdit::Owner {
                    object: card,
                    player: PlayerId(2),
                }],
            )
            .unwrap();
        let successor = draft
            .engine()
            .state
            .components
            .get(component)
            .unwrap()
            .current_object
            .unwrap();
        assert_ne!(successor, card);
        assert_eq!(draft.engine().owner(successor), Some(PlayerId(2)));
        assert_eq!(
            draft
                .engine()
                .state
                .active_object(successor)
                .unwrap()
                .location,
            draft.engine().location(zone, Some(PlayerId(2)))
        );
        let fork = draft.fork(1, MatchId([22; 16])).unwrap();
        let restored =
            MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
                .unwrap();
        assert_eq!(restored.serialization_record(), fork.serialization_record());
        assert_eq!(source.serialization_record(), original);
    }
}

#[test]
fn authored_control_is_a_real_layer_effect_and_ownership_is_independent() {
    let (_, mut draft, object) = permanent_draft();
    draft
        .apply(
            1,
            &[PositionEdit::Controller {
                object,
                player: PlayerId(2),
            }],
        )
        .unwrap();
    assert_eq!(draft.engine().controller(object), Some(PlayerId(2)));
    assert_eq!(draft.engine().owner(object), Some(PlayerId(1)));
    let fork = draft.fork(2, MatchId([23; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    assert_eq!(restored.controller(object), Some(PlayerId(2)));
    assert_eq!(restored.serialization_record(), fork.serialization_record());
    draft
        .apply(
            2,
            &[
                PositionEdit::Owner {
                    object,
                    player: PlayerId(2),
                },
                PositionEdit::Controller {
                    object,
                    player: PlayerId(1),
                },
            ],
        )
        .unwrap();
    assert_eq!(draft.engine().owner(object), Some(PlayerId(2)));
    assert_eq!(draft.engine().controller(object), Some(PlayerId(1)));
    draft
        .apply(
            3,
            &[PositionEdit::Move {
                object,
                destination: EditorZone::Graveyard(PlayerId(2)),
                placement: RegionPlacement::Top,
            }],
        )
        .unwrap();
    let grave = draft.engine().objects_in(
        draft
            .engine()
            .location(ZoneKind::Graveyard, Some(PlayerId(2))),
    )[0];
    assert_eq!(draft.engine().controller(grave), None);
    assert_eq!(draft.engine().owner(grave), Some(PlayerId(2)));
    draft.validate(4).unwrap();
}

#[test]
fn negative_properties_and_foreign_players_roll_back_whole_batches() {
    let (_, mut draft, object) = permanent_draft();
    let original = draft.engine().serialization_record();
    for invalid in [
        PositionEdit::MarkedDamage {
            object,
            value: (-1_i64).into(),
        },
        PositionEdit::ObjectCounter {
            object,
            counter: CounterKind::Charge,
            value: (-1_i64).into(),
        },
        PositionEdit::PlayerCounter {
            player: PlayerId(2),
            counter: CounterKind::Poison,
            value: (-1_i64).into(),
        },
        PositionEdit::Owner {
            object,
            player: PlayerId(9),
        },
        PositionEdit::Controller {
            object,
            player: PlayerId(9),
        },
    ] {
        assert!(
            draft
                .apply(
                    1,
                    &[
                        PositionEdit::Owner {
                            object,
                            player: PlayerId(2)
                        },
                        invalid
                    ]
                )
                .is_err()
        );
        assert_eq!(draft.revision(), 1);
        assert_eq!(draft.engine().serialization_record(), original);
    }
}
