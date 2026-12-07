use super::*;
use crate::state::{
    Duration, HistoryFactKind, HistoryObservation, HistoryObservationKind, HistoryRecipient,
    HistorySpan, ManaExpiry, ManaKind, ManaUnit, ObjectReference, TurnIdRef,
};
use crate::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome};
use vizier_core::{ActorId, ClientCommandId};

fn pass(engine: &mut MagicEngine) {
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("priority");
    };
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1000),
        actor: ActorId(u64::from(holder.0)),
        player: holder,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let result = engine.submit(meta, MagicCommand::PassPriority);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

#[test]
fn every_constructed_priority_boundary_restores_and_continues_through_real_play() {
    let mut source = engine();
    source.set_execution_mode(crate::ExecutionMode::Production);
    let original = source.serialization_record();
    for boundary in EditorTurnBoundary::ALL {
        for (player, history) in [
            (PlayerId(1), EditorTurnHistory::RetainCurrent),
            (PlayerId(1), EditorTurnHistory::NewTurn),
            (PlayerId(2), EditorTurnHistory::NewTurn),
        ] {
            let mut draft = source.begin_position_edit().unwrap();
            draft
                .apply(
                    0,
                    &[PositionEdit::Turn {
                        player,
                        boundary,
                        history,
                    }],
                )
                .unwrap();
            let mut fork = draft.fork(1, MatchId([12; 16])).unwrap();
            assert!(
                fork.begin_position_edit().is_ok(),
                "empty combat is editable"
            );
            let part = boundary.part();
            assert_eq!(
                (fork.active_flow().turn.phase, fork.active_flow().turn.step),
                (part.phase, part.step)
            );
            assert_eq!(fork.active_player(), Some(player));
            assert!(
                matches!(&fork.active_flow().priority, PriorityState::Window { holder, passed, .. } if *holder == player && passed.is_empty())
            );
            let mut restored = MagicEngine::from_serialization_record(
                fork.pack.clone(),
                fork.serialization_record(),
            )
            .unwrap();
            for _ in 0..2 {
                pass(&mut fork);
                pass(&mut restored);
            }
            assert_eq!(fork.state, restored.state, "{boundary:?}, {history:?}");
            assert_eq!(source.serialization_record(), original);
        }
    }
}

fn with_turn_facts() -> (MagicEngine, ObjectId) {
    let source = engine();
    let mut draft = source.begin_position_edit().unwrap();
    let hand = source.objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    draft
        .apply(
            0,
            &[PositionEdit::Move {
                object: hand,
                destination: EditorZone::Battlefield,
                placement: RegionPlacement::Top,
            }],
        )
        .unwrap();
    let mut setup = SemanticSetup::new(draft.engine().clone()).unwrap();
    let engine = setup.engine();
    let permanent = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    let turn = engine.active_flow().turn.turn;
    let player = engine.player(PlayerId(1)).unwrap();
    let mut usage = player.turn_usage.clone();
    usage.lands_played = 2_i64.into();
    usage.cards_drawn = 1_i64.into();
    usage.spells_cast = 3_i64.into();
    let mana = [
        ManaExpiry::Step,
        ManaExpiry::Phase,
        ManaExpiry::Turn,
        ManaExpiry::Never,
    ]
    .into_iter()
    .map(|expires| ManaUnit {
        kind: ManaKind::Green,
        amount: 1_i64.into(),
        source: ObjectReference::Live(permanent),
        produced_by: vizier_core::EventSeq(engine.state.next_event.0 - 1),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires,
    })
    .collect();
    let ObjectRole::Permanent(card) = &engine.state.active_object(permanent).unwrap().role else {
        panic!("permanent");
    };
    let mut damage = card.damage.clone();
    damage.marked = 1_i64.into();
    damage.last_marked_at = Some(vizier_core::EventSeq(engine.state.next_event.0 - 1));
    let before = engine.active_game().rules_history.clone();
    let mut after = before.clone();
    after
        .observe(&HistoryObservation {
            flow,
            turn,
            kind: HistoryObservationKind::Damage {
                source: Some(ObjectReference::Live(permanent)),
                source_types: 1,
                recipient_types: 0,
                recipient: HistoryRecipient::Player(PlayerId(2)),
                amount: 1_i64.into(),
            },
        })
        .unwrap();
    setup
        .stage(vec![
            MagicEventKind::TurnUsageChanged {
                game,
                player: PlayerId(1),
                before: player.turn_usage.clone(),
                after: usage,
            },
            MagicEventKind::ManaChanged {
                game,
                player: PlayerId(1),
                before: player.mana.clone(),
                after: mana,
            },
            MagicEventKind::DamageChanged {
                object: permanent,
                before: card.damage.clone(),
                after: damage,
            },
            MagicEventKind::RulesHistoryChanged {
                game,
                before,
                after,
            },
        ])
        .unwrap();
    (setup.finish_at_observed_boundary().unwrap(), permanent)
}

#[test]
fn fresh_turn_expires_resources_and_resets_only_turn_history_without_untapping_or_drawing() {
    let (source, permanent) = with_turn_facts();
    let original = source.serialization_record();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[
                PositionEdit::Tapped {
                    object: permanent,
                    value: true,
                },
                PositionEdit::Turn {
                    player: PlayerId(2),
                    boundary: EditorTurnBoundary::Draw,
                    history: EditorTurnHistory::NewTurn,
                },
            ],
        )
        .unwrap();
    let next = draft.engine();
    assert_eq!(
        next.active_flow().turn.turn.0,
        source.active_flow().turn.turn.0 + 1
    );
    assert_eq!(
        next.active_flow().turn.ordinal,
        source.active_flow().turn.ordinal + 1
    );
    for player in next.active_game().players.values() {
        assert_eq!(player.turn_usage.turn, next.active_flow().turn.turn);
        assert_eq!(player.turn_usage.lands_played.get(), 0);
        assert_eq!(player.turn_usage.cards_drawn.get(), 0);
        assert_eq!(player.turn_usage.spells_cast.get(), 0);
        assert_eq!(
            next.objects_in(next.location(ZoneKind::Hand, Some(player.id))),
            source.objects_in(source.location(ZoneKind::Hand, Some(player.id)))
        );
    }
    let mana = &next.player(PlayerId(1)).unwrap().mana;
    assert_eq!(mana.len(), 1);
    assert_eq!(mana[0].expires, ManaExpiry::Never);
    let ObjectRole::Permanent(card) = &next.state.active_object(permanent).unwrap().role else {
        panic!("permanent");
    };
    assert!(card.tapped);
    assert_eq!(card.damage.marked.get(), 0);
    assert!(card.damage.last_marked_at.is_none());
    let facts = &next.active_game().rules_history.facts;
    assert!(facts.iter().all(|fact| fact.span == HistorySpan::Game));
    assert!(
        facts
            .iter()
            .any(|fact| matches!(fact.kind, HistoryFactKind::DamagedThisGame { .. }))
    );
    assert!(facts.iter().any(|fact| matches!(
        fact.kind,
        HistoryFactKind::TurnEnded {
            player: PlayerId(1)
        }
    )));
    assert_eq!(source.serialization_record(), original);
}

#[test]
fn retaining_turn_preserves_damage_usage_and_history_but_expires_phase_mana() {
    let (source, permanent) = with_turn_facts();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::Turn {
                player: PlayerId(1),
                boundary: EditorTurnBoundary::PostcombatMain,
                history: EditorTurnHistory::RetainCurrent,
            }],
        )
        .unwrap();
    let next = draft.engine();
    assert_eq!(next.active_flow().turn.turn, source.active_flow().turn.turn);
    assert_eq!(
        next.active_game().rules_history,
        source.active_game().rules_history
    );
    assert_eq!(
        next.player(PlayerId(1)).unwrap().turn_usage,
        source.player(PlayerId(1)).unwrap().turn_usage
    );
    assert_eq!(
        next.state.active_object(permanent).unwrap().role,
        source.state.active_object(permanent).unwrap().role
    );
    let mana = &next.player(PlayerId(1)).unwrap().mana;
    assert_eq!(
        mana.iter().map(|unit| unit.expires).collect::<Vec<_>>(),
        vec![ManaExpiry::Turn, ManaExpiry::Never]
    );
}

#[test]
fn retaining_history_cannot_switch_players_and_failed_batches_leave_no_partial_turn() {
    let source = engine();
    let mut draft = source.begin_position_edit().unwrap();
    let before = draft.engine().serialization_record();
    assert_eq!(
        draft.apply(
            0,
            &[PositionEdit::Turn {
                player: PlayerId(2),
                boundary: EditorTurnBoundary::End,
                history: EditorTurnHistory::RetainCurrent
            }]
        ),
        Err(PositionEditError::TurnHistoryPlayer)
    );
    assert_eq!(
        draft.apply(
            0,
            &[
                PositionEdit::Turn {
                    player: PlayerId(2),
                    boundary: EditorTurnBoundary::End,
                    history: EditorTurnHistory::NewTurn
                },
                PositionEdit::Life {
                    player: PlayerId(9),
                    value: 30_i64.into()
                },
            ]
        ),
        Err(PositionEditError::MissingPlayer)
    );
    assert_eq!(draft.revision(), 0);
    assert_eq!(draft.engine().serialization_record(), before);
}

#[test]
fn new_turn_expires_old_temporal_effects_and_preserves_other_turn_deadlines() {
    let (source, permanent) = with_turn_facts();
    let mut setup = SemanticSetup::new(source).unwrap();
    let engine = setup.engine();
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    let turn = engine.active_flow().turn.turn;
    let ids = engine.state.effects().next_ids(5).unwrap();
    let durations = [
        Duration::UntilEndOfTurn(TurnIdRef { game, flow, turn }),
        Duration::UntilEndOfCombat(TurnIdRef { game, flow, turn }),
        Duration::UntilNextTurn {
            game,
            flow,
            player: PlayerId(2),
            created_during: turn,
        },
        Duration::UntilNextTurn {
            game,
            flow,
            player: PlayerId(1),
            created_during: turn,
        },
        Duration::Permanent,
    ];
    let events = ids
        .iter()
        .zip(durations)
        .map(|(id, duration)| {
            let MagicEventKind::EffectCreated(mut effect) =
                engine.rules_query().base_power_toughness_effect(
                    *id,
                    &ObjectReference::Live(permanent),
                    PlayerId(1),
                    vizier_content_magic::ProgramId::from_index(u32::MAX),
                    permanent,
                    (3, Some(3)),
                )
            else {
                panic!("continuous effect");
            };
            effect.duration = duration;
            MagicEventKind::EffectCreated(effect)
        })
        .collect();
    setup.stage(events).unwrap();
    let source = setup.finish_at_observed_boundary().unwrap();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::Turn {
                player: PlayerId(2),
                boundary: EditorTurnBoundary::PrecombatMain,
                history: EditorTurnHistory::NewTurn,
            }],
        )
        .unwrap();
    for id in &ids[..3] {
        assert!(draft.engine().state.effects().get(*id).is_none());
    }
    for id in &ids[3..] {
        assert_eq!(
            draft.engine().state.effects().get(*id),
            source.state.effects().get(*id)
        );
    }
    let fork = draft.fork(1, MatchId([13; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    assert_eq!(restored.state, fork.state);
}

#[test]
fn a_real_stack_spell_and_its_delayed_rebound_registration_refuse_turn_reconstruction() {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000007288","name":"Generic Rebound Renewal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target player gains 3 life.\nRebound","keywords":["Rebound"]}"#).unwrap();
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000007288")
        .unwrap();
    let mut source = MagicEngine::new_with_opening_hands(
        MatchId([14; 16]),
        [14; 32],
        pack,
        [(PlayerId(1), vec![card; 4]), (PlayerId(2), vec![card; 4])],
        1,
    )
    .unwrap();
    let object = source.objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let meta = MagicCommandMeta {
        match_id: source.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: source.state.revision,
        origin: CommandOrigin::Player,
    };
    let MagicOutcome::Suspended(targets) = source.submit(meta, MagicCommand::CastSpell { object })
    else {
        panic!("target choice");
    };
    let command = targets
        .choose_single(crate::Target::Player(PlayerId(1)))
        .unwrap();
    assert!(matches!(
        source.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    let original = source.serialization_record();
    let edit = PositionEdit::Turn {
        player: PlayerId(2),
        boundary: EditorTurnBoundary::Upkeep,
        history: EditorTurnHistory::NewTurn,
    };
    let mut draft = source.begin_position_edit().unwrap();
    assert_eq!(
        draft.apply(0, std::slice::from_ref(&edit)),
        Err(PositionEditError::TurnStackNotEmpty)
    );
    assert_eq!(source.serialization_record(), original);
    assert_eq!(draft.revision(), 0);
    pass(&mut source);
    pass(&mut source);
    assert!(source.stack_objects().is_empty());
    assert!(
        source
            .state
            .active_effects()
            .any(|(_, effect)| matches!(effect.kind, crate::state::EffectKind::DelayedTrigger(_)))
    );
    let original = source.serialization_record();
    let mut draft = source.begin_position_edit().unwrap();
    assert_eq!(
        draft.apply(0, &[edit]),
        Err(PositionEditError::TurnScheduledEffects)
    );
    assert_eq!(source.serialization_record(), original);
    assert_eq!(draft.revision(), 0);
    // The restriction belongs to turn construction, not ordinary life editing.
    draft
        .apply(
            0,
            &[PositionEdit::Life {
                player: PlayerId(1),
                value: 25_i64.into(),
            }],
        )
        .unwrap();
}
