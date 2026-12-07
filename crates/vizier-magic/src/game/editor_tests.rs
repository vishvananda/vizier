use super::*;
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::ValidateDomain;

#[path = "editor_action_tests.rs"]
mod action;

#[path = "editor_attachment_tests.rs"]
mod attachment;
#[path = "editor_object_tests.rs"]
mod object;
#[path = "editor_setup_tests.rs"]
mod setup;
#[path = "editor_sideboard_tests.rs"]
mod sideboard;
#[path = "editor_spell_tests.rs"]
mod spell;
#[path = "editor_stack_tests.rs"]
mod stack;
#[path = "editor_stack_targets_tests.rs"]
mod targets;
#[path = "editor_turn_tests.rs"]
mod turn;

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009971","name":"Editor Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009972","name":"Editor Zero","layout":"normal","mana_cost":"{0}","type_line":"Creature — Construct","oracle_text":"","power":"0","toughness":"0"}"#,
        "\n",
    )).expect("compiled card");
    let definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009971")
        .unwrap();
    MagicEngine::new_puzzle(
        MatchId([1; 16]),
        [2; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: [PlayerId(1), PlayerId(2)]
                .into_iter()
                .flat_map(|owner| {
                    [ZoneKind::Hand, ZoneKind::Library, ZoneKind::Library].map(|zone| PuzzleCard {
                        definition,
                        owner,
                        zone,
                        tapped: false,
                        plus_one_counters: 0,
                        attached_to: None,
                    })
                })
                .collect(),
        },
    )
    .expect("position")
}

#[test]
fn life_and_move_fork_preserve_source_and_restore_exactly() {
    let source = engine();
    let original = source.serialization_record();
    let hand = source.objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[
                PositionEdit::Life {
                    player: PlayerId(1),
                    value: 13_i64.into(),
                },
                PositionEdit::Move {
                    object: hand,
                    destination: EditorZone::Battlefield,
                    placement: RegionPlacement::Top,
                },
            ],
        )
        .unwrap();
    assert_eq!(draft.revision(), 1);
    assert_eq!(source.serialization_record(), original);
    let fork = draft.fork(1, MatchId([3; 16])).unwrap();
    assert_eq!(fork.match_id(), MatchId([3; 16]));
    assert_eq!(fork.player(PlayerId(1)).unwrap().life, 13_i64.into());
    assert!(
        fork.objects_in(fork.location(ZoneKind::Hand, Some(PlayerId(1))))
            .is_empty()
    );
    assert_eq!(
        fork.objects_in(fork.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    assert_eq!(restored.serialization_record(), fork.serialization_record());
}

#[test]
fn failed_batch_and_stale_writer_leave_draft_unchanged() {
    let source = engine();
    let mut draft = source.begin_position_edit().unwrap();
    let before = draft.engine().serialization_record();
    assert_eq!(
        draft.apply(
            0,
            &[
                PositionEdit::Life {
                    player: PlayerId(1),
                    value: 12_i64.into()
                },
                PositionEdit::Life {
                    player: PlayerId(9),
                    value: 10_i64.into()
                },
            ]
        ),
        Err(PositionEditError::MissingPlayer)
    );
    assert_eq!(draft.revision(), 0);
    assert_eq!(draft.engine().serialization_record(), before);
    assert_eq!(
        draft.apply(
            1,
            &[PositionEdit::Life {
                player: PlayerId(1),
                value: 9_i64.into()
            }]
        ),
        Err(PositionEditError::StaleRevision)
    );
    assert!(matches!(
        draft.fork(0, source.match_id()),
        Err(PositionEditError::InvalidFork)
    ));
}

#[test]
fn reorder_requires_exact_membership_and_preserves_card_identity() {
    let source = engine();
    let location = source.location(ZoneKind::Library, Some(PlayerId(1)));
    let original = source.objects_in(location).to_vec();
    let mut draft = source.begin_position_edit().unwrap();
    let mut reversed = original.clone();
    reversed.reverse();
    draft
        .apply(
            0,
            &[PositionEdit::Reorder {
                zone: EditorZone::Library(PlayerId(1)),
                objects: reversed.clone(),
            }],
        )
        .unwrap();
    assert_eq!(draft.engine().objects_in(location), reversed);
    assert_eq!(source.objects_in(location), original);
    assert_eq!(
        draft.apply(
            1,
            &[PositionEdit::Reorder {
                zone: EditorZone::Library(PlayerId(1)),
                objects: vec![original[0]; 2]
            }]
        ),
        Err(PositionEditError::InvalidOrder)
    );
}

#[test]
fn nonpositive_life_is_a_draft_until_normal_rules_settle_the_fork() {
    for mode in [
        crate::ExecutionMode::Production,
        crate::ExecutionMode::Search,
        crate::ExecutionMode::Checked,
    ] {
        check_nonpositive_life(mode);
    }
}

fn check_nonpositive_life(mode: crate::ExecutionMode) {
    let mut source = engine();
    source.set_execution_mode(mode);
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::Life {
                player: PlayerId(2),
                value: (-2_i64).into(),
            }],
        )
        .unwrap();
    assert_eq!(
        draft.engine().player(PlayerId(2)).unwrap().life,
        (-2_i64).into()
    );
    let before = draft.engine().serialization_record();
    let validated = draft.validate(1).unwrap();
    assert_eq!(validated.execution_mode, mode);
    assert!(matches!(
        validated.state.status(),
        crate::state::MatchStatus::Ended { .. }
    ));
    assert_eq!(draft.engine().serialization_record(), before);
    assert!(matches!(
        draft.validate(0),
        Err(PositionEditError::StaleRevision)
    ));
    let fork = draft.fork(1, MatchId([4; 16])).unwrap();
    assert_eq!(fork.execution_mode, mode);
    assert!(!matches!(
        fork.player(PlayerId(2)).unwrap().participation,
        crate::state::PlayerParticipation::Playing
    ));
    assert!(matches!(
        fork.begin_position_edit(),
        Err(PositionEditError::UnsafeBoundary)
    ));
    MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record()).unwrap();
}

#[test]
fn validation_previews_state_based_zone_changes_without_consuming_the_draft() {
    for mode in [
        crate::ExecutionMode::Production,
        crate::ExecutionMode::Search,
        crate::ExecutionMode::Checked,
    ] {
        check_zero_toughness(mode);
    }
}

fn check_zero_toughness(mode: crate::ExecutionMode) {
    let mut source = engine();
    source.set_execution_mode(mode);
    let original = source.serialization_record();
    let definition = source
        .pack
        .id_for_oracle("00000000-0000-4000-8000-000000009972")
        .unwrap();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::Add {
                definition,
                owner: PlayerId(1),
                destination: EditorZone::Battlefield,
                placement: RegionPlacement::Top,
            }],
        )
        .unwrap();
    let battlefield = source.location(ZoneKind::Battlefield, None);
    let object = draft.engine().objects_in(battlefield)[0];
    let component = draft
        .engine()
        .state
        .active_object(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    let before = draft.engine().serialization_record();
    let validated = draft.validate(1).unwrap();
    assert!(validated.objects_in(battlefield).is_empty());
    let graveyard = validated.location(ZoneKind::Graveyard, Some(PlayerId(1)));
    let successor = validated.objects_in(graveyard)[0];
    assert_ne!(object, successor);
    assert_eq!(
        validated
            .state
            .active_object(successor)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .components(),
        &[component]
    );
    assert_eq!(draft.engine().serialization_record(), before);
    assert_eq!(source.serialization_record(), original);
    assert_eq!(
        draft.validate(1).unwrap().serialization_record(),
        validated.serialization_record()
    );
    let fork = draft.fork(1, MatchId([9; 16])).unwrap();
    assert_eq!(fork.objects_in(graveyard), validated.objects_in(graveyard));
    MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record()).unwrap();
}

#[test]
fn added_cards_get_distinct_physical_identity_and_survive_fork_restore() {
    let source = engine();
    let before = source.serialization_record();
    let definition = source
        .pack
        .id_for_oracle("00000000-0000-4000-8000-000000009971")
        .unwrap();
    let zones = [
        EditorZone::Hand(PlayerId(1)),
        EditorZone::Library(PlayerId(1)),
        EditorZone::Graveyard(PlayerId(1)),
        EditorZone::Battlefield,
        EditorZone::Exile,
    ];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &zones.map(|destination| PositionEdit::Add {
                definition,
                owner: PlayerId(1),
                destination,
                placement: RegionPlacement::Top,
            }),
        )
        .unwrap();
    let state = draft.engine().state();
    state.validate().unwrap();
    assert_eq!(
        state.components.len(),
        source.state.components.len() + zones.len()
    );
    let mut new_components = BTreeSet::new();
    for zone in zones {
        let location = zone_location(draft.engine(), zone).unwrap();
        let objects = draft.engine().objects_in(location);
        assert_eq!(objects.len(), source.objects_in(location).len() + 1);
        let added = objects
            .iter()
            .find(|id| source.state.active_object(**id).is_none())
            .unwrap();
        let card = state.active_object(*added).unwrap();
        assert_eq!(draft.engine().owner(*added), Some(PlayerId(1)));
        let component = card.representation.card_like().unwrap().components()[0];
        assert!(new_components.insert(component));
        assert_eq!(
            state.components.get(component).unwrap().current_object,
            Some(*added)
        );
        assert!(
            !draft
                .engine()
                .player(PlayerId(1))
                .unwrap()
                .outside_game
                .contains(&component)
        );
        if let ObjectRole::Permanent(permanent) = &card.role {
            assert_eq!(permanent.controlled_since, card.created_at);
            assert!(!permanent.tapped);
        }
    }
    let fork = draft.fork(1, MatchId([5; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    assert_eq!(restored.serialization_record(), fork.serialization_record());
    assert_eq!(source.serialization_record(), before);
}

#[test]
fn removal_retains_history_identity_without_making_a_wish_card() {
    let source = engine();
    let before = source.serialization_record();
    let hand = source.objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let component = source
        .state
        .active_object(hand)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(0, &[PositionEdit::Remove { object: hand }])
        .unwrap();
    assert!(draft.engine().state.active_object(hand).is_none());
    let physical = draft.engine().state.components.get(component).unwrap();
    assert_eq!(physical.current_object, None);
    assert_eq!(
        draft.engine().state.components.len(),
        source.state.components.len()
    );
    assert!(
        !draft
            .engine()
            .player(PlayerId(1))
            .unwrap()
            .outside_game
            .contains(&component)
    );
    draft.engine().state.validate().unwrap();
    let fork = draft.fork(1, MatchId([6; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    assert!(restored.state.active_object(hand).is_none());
    assert!(
        !restored
            .player(PlayerId(1))
            .unwrap()
            .outside_game
            .contains(&component)
    );
    assert_eq!(source.serialization_record(), before);
}

#[test]
fn invalid_add_or_remove_rolls_back_prior_creation_in_the_batch() {
    let source = engine();
    let definition = source
        .pack
        .id_for_oracle("00000000-0000-4000-8000-000000009971")
        .unwrap();
    let add = PositionEdit::Add {
        definition,
        owner: PlayerId(1),
        destination: EditorZone::Hand(PlayerId(1)),
        placement: RegionPlacement::Top,
    };
    let mut draft = source.begin_position_edit().unwrap();
    let before = draft.engine().serialization_record();
    for invalid in [
        PositionEdit::Add {
            definition: DefinitionId::from_index(u32::MAX),
            owner: PlayerId(1),
            destination: EditorZone::Battlefield,
            placement: RegionPlacement::Top,
        },
        PositionEdit::Add {
            definition,
            owner: PlayerId(1),
            destination: EditorZone::Hand(PlayerId(2)),
            placement: RegionPlacement::Top,
        },
        PositionEdit::Remove {
            object: ObjectId::try_from_parts(100_000, 1).unwrap(),
        },
    ] {
        assert!(draft.apply(0, &[add.clone(), invalid]).is_err());
        assert_eq!(draft.revision(), 0);
        assert_eq!(draft.engine().serialization_record(), before);
    }
}

#[test]
fn nonpermanent_cannot_be_added_or_moved_to_battlefield() {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009972","name":"Editor Thought","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Draw a card."}"#,
        "\n"
    )).unwrap();
    let definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009972")
        .unwrap();
    let source = MagicEngine::new_puzzle(
        MatchId([8; 16]),
        [2; 32],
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
    let object = source.objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut draft = source.begin_position_edit().unwrap();
    for edit in [
        PositionEdit::Add {
            definition,
            owner: PlayerId(1),
            destination: EditorZone::Battlefield,
            placement: RegionPlacement::Top,
        },
        PositionEdit::Move {
            object,
            destination: EditorZone::Battlefield,
            placement: RegionPlacement::Top,
        },
    ] {
        assert_eq!(
            draft.apply(0, &[edit]),
            Err(PositionEditError::UnsupportedObject)
        );
        assert_eq!(draft.revision(), 0);
    }
}

#[test]
fn recorded_editor_shuffle_preserves_instances_and_match_randomness() {
    let source = engine();
    let original = source.serialization_record();
    let zone = EditorZone::Library(PlayerId(1));
    let location = source.location(ZoneKind::Library, Some(PlayerId(1)));
    let before = source.objects_in(location).to_vec();
    let seed = [42; 32];
    let mut first = source.begin_position_edit().unwrap();
    let mut repeat = source.begin_position_edit().unwrap();
    first
        .apply(0, &[PositionEdit::Shuffle { zone, seed }])
        .unwrap();
    repeat
        .apply(0, &[PositionEdit::Shuffle { zone, seed }])
        .unwrap();
    assert_eq!(
        first.engine().serialization_record(),
        repeat.engine().serialization_record()
    );
    assert_eq!(first.engine().state.rng, source.state.rng);
    let after = first.engine().objects_in(location);
    assert_eq!(
        before.iter().collect::<BTreeSet<_>>(),
        after.iter().collect::<BTreeSet<_>>()
    );
    for object in &before {
        assert_eq!(
            source.state.active_object(*object),
            first.engine().state.active_object(*object)
        );
    }
    let unchanged = first.engine().serialization_record();
    assert_eq!(
        first.apply(
            1,
            &[PositionEdit::Shuffle {
                zone: EditorZone::Hand(PlayerId(1)),
                seed
            }]
        ),
        Err(PositionEditError::InvalidOrder)
    );
    assert_eq!(first.engine().serialization_record(), unchanged);
    assert_eq!(source.serialization_record(), original);
    let fork = first.fork(1, MatchId([8; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    assert_eq!(restored.serialization_record(), fork.serialization_record());
}
