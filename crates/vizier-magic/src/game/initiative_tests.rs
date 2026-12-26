//! Exercise the shared designation adapter through the real inherent stack path.
use super::{
    MagicEngine, MagicOutcome, initiative,
    test_support::{self, Driver},
};
use crate::state::{InherentAbilityKind, ObjectRole, RulesSource};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn take(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId) {
    driver.restored.clear();
    let mut mutations = Vec::new();
    initiative::plan_take(engine, player, &mut mutations).unwrap();
    let starter = engine.priority_starter();
    let meta = driver.meta(engine, starter);
    let outcome = engine.commit_with_state_based(
        meta,
        RulesSource::Rule(crate::state::initiative::RULE),
        mutations,
        starter,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
}
fn venture(engine: &mut MagicEngine, driver: &mut Driver) -> crate::PendingVentureDecision {
    driver.pass_holder(engine);
    let outcome = driver.pass_holder(engine);
    let MagicOutcome::SuspendedVenture(choice) = outcome else {
        panic!("inherent venture: {outcome:?}");
    };
    let cursor = engine.in_flight.as_ref().unwrap();
    let rebuilt = super::resolution_evaluation::rebuild_venture_prefix(
        engine,
        cursor.subject.object(),
        choice.player,
    )
    .unwrap();
    assert_eq!(Some(rebuilt), cursor.evaluation);
    driver.checkpoint(engine);
    assert_recipient_roots(engine);
    choice
}
fn finish_entrance(engine: &mut MagicEngine, driver: &mut Driver) {
    driver.pass_holder(engine);
    let outcome = driver.pass_holder(engine);
    match outcome {
        MagicOutcome::SuspendedObjectChoice(choice) => {
            assert_recipient_roots(engine);
            driver.checkpoint(engine);
            let command = choice
                .choose(choice.candidates[0])
                .expect("basic land is available");
            driver.commit(engine, choice.player, command);
        }
        MagicOutcome::SuspendedObjectGroup(choice) => {
            let command = choice
                .choose(Vec::new())
                .expect("optional search may fail to find");
            driver.commit(engine, choice.player, command);
        }
        MagicOutcome::Committed(_) => {}
        other => panic!("entrance room: {other:?}"),
    }
}
pub(super) fn taking_retaking_and_transfer_keep_independent_dungeon_progress() {
    crate::state::initiative::tests::absent_and_departed_players_cannot_take_the_initiative();
    crate::state::initiative::tests::acquisition_transfer_and_retaking_use_replayable_player_designations();
    crate::state::initiative::tests::duplicate_or_malformed_holder_records_are_refused_without_changes();
    crate::state::initiative::tests::unrelated_designations_survive_both_sides_of_a_transfer();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000725","name":"Generic Initiative Subject","layout":"normal","type_line":"Creature","power":"2","toughness":"3","oracle_text":"When this creature enters, you take the initiative."}"#;
    let sources = format!("{}\n{source}", test_support::CARDS);
    let (mut engine, _, mut driver, _, _) =
        test_support::setup_battlefield(MatchId([72; 16]), &sources, &[test_support::BEARS], &[]);
    driver.enter_main(&mut engine);
    take(&mut engine, &mut driver, A);
    assert_eq!(crate::state::initiative::holder(&engine.state), Ok(Some(A)));
    assert!(
        matches!(&engine.rules_query().object(engine.stack_objects()[0]).unwrap().role,ObjectRole::InherentAbility(ability) if ability.kind==InherentAbilityKind::VentureIntoUndercity)
    );
    let choice = venture(&mut engine, &mut driver);
    assert_eq!(choice.options.len(), 1);
    let command = choice.choose(choice.options[0]).unwrap();
    driver.commit(&mut engine, A, command);
    finish_entrance(&mut engine, &mut driver);
    assert_eq!(
        engine.state.active_instance().dungeons[&A]
            .visit
            .unwrap()
            .room()
            .0,
        1
    );
    take(&mut engine, &mut driver, A);
    let choice = venture(&mut engine, &mut driver);
    assert_eq!(choice.options.len(), 2);
    let command = choice
        .choose(crate::VentureOption::Room(
            vizier_content_magic::dungeon::DungeonRoomId(3),
        ))
        .unwrap();
    driver.commit(&mut engine, A, command);
    // Empty or short libraries may cause a scry decision; answer its legal empty bottom set.
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    match outcome {
        MagicOutcome::SuspendedObjectGroup(choice) => {
            let command = choice.choose(Vec::new()).unwrap();
            driver.commit(&mut engine, A, command);
        }
        MagicOutcome::Committed(_) => {}
        other => panic!("scry: {other:?}"),
    }
    take(&mut engine, &mut driver, B);
    let choice = venture(&mut engine, &mut driver);
    let command = choice.choose(choice.options[0]).unwrap();
    driver.commit(&mut engine, B, command);
    finish_entrance(&mut engine, &mut driver);
    assert_eq!(crate::state::initiative::holder(&engine.state), Ok(Some(B)));
    assert_rule_event_filters(&engine);
    assert_eq!(
        engine.state.active_instance().dungeons[&A]
            .visit
            .unwrap()
            .room()
            .0,
        3
    );
    assert_eq!(
        engine.state.active_instance().dungeons[&B]
            .visit
            .unwrap()
            .room()
            .0,
        1
    );
    finish_throne_route(&mut engine, &mut driver);
}

fn assert_recipient_roots(engine: &MagicEngine) {
    for viewer in [A, B] {
        let mut projection = crate::ViewerProjection::for_player_view(viewer, 1);
        let cursor = crate::recipient::ObservationCursor::new(
            crate::recipient::StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: crate::recipient::CURSOR_SCHEMA,
            },
            crate::recipient::Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let view = engine
            .player_view(&mut projection, cursor, |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .expect("initiative recipient export");

        let graph = view.recipient().graph();
        let truth = test_support::recipient_audit_truth(engine, &projection, &view);
        if engine
            .pending_object_choice_decision()
            .is_some_and(|choice| choice.authority != viewer)
        {
            assert!(
                matches!(
                    MagicEngine::from_semantic_graph(
                        MatchId([73; 16]),
                        [74; 32],
                        engine.pack.clone(),
                        graph,
                        &truth
                    ),
                    Err(crate::SimulationError::IncompleteKnowledge)
                ),
                "a private library search does not disclose its continuation to the other player"
            );
            continue;
        }
        let mut invalid = graph.clone();
        let designation = invalid
            .players
            .iter()
            .flat_map(|p| &p.designations)
            .find(|d| d.kind == crate::state::initiative::DESIGNATION)
            .unwrap()
            .clone();
        let other = invalid
            .players
            .iter_mut()
            .find(|p| {
                p.designations
                    .iter()
                    .all(|d| d.kind != crate::state::initiative::DESIGNATION)
            })
            .unwrap();
        other.designations.push(designation);
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([73; 16]),
                [74; 32],
                engine.pack.clone(),
                &invalid,
                &truth
            )
            .is_err(),
            "duplicate initiative holders are not admitted"
        );
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([73; 16]),
            [74; 32],
            engine.pack.clone(),
            graph,
            &truth,
        )
        .unwrap_or_else(|error| {
            panic!(
                "initiative independent root {viewer:?} progress={:?}: {error:?}",
                graph.players.iter().map(|p| &p.dungeon).collect::<Vec<_>>()
            )
        });
        assert_eq!(
            crate::state::initiative::holder(&root.state),
            crate::state::initiative::holder(&engine.state)
        );
        assert_eq!(
            root.pending_venture_decision().map(|p| p.options),
            engine.pending_venture_decision().map(|p| p.options)
        );
        answer_root_choice(&mut root);
    }
}

fn advance_to(engine: &mut MagicEngine, driver: &mut Driver, room: u16) {
    take(engine, driver, A);
    let choice = venture(engine, driver);
    let option = crate::VentureOption::Room(vizier_content_magic::dungeon::DungeonRoomId(room));
    driver.commit(engine, A, choice.choose(option).unwrap());
}

fn assert_rule_event_filters(engine: &MagicEngine) {
    use crate::state::{
        DamageEvent, DamageRecipient, DamageSourceAssignment, InherentAbilityKind, MagicEventKind,
        ObjectReference, PendingTriggerOrigin,
    };
    let mut event = engine
        .batches()
        .last()
        .unwrap()
        .events
        .last()
        .unwrap()
        .clone();
    let creature = engine
        .creatures()
        .into_iter()
        .find(|id| engine.owner(*id) == Some(A))
        .unwrap();
    let assignment = DamageSourceAssignment {
        source: ObjectReference::Live(creature),
        combat: true,
        deathtouch: false,
        infect: None,
        recipients: vec![DamageRecipient::Player {
            game: engine.state.active_game_id(),
            player: B,
            amount: 1.into(),
        }],
        exceptions: crate::state::DamageExceptions::default(),
    };
    let observe = |event: &crate::state::CommittedEvent| {
        initiative::after_event(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            event,
            &[],
        )
        .unwrap()
    };
    event.kind = MagicEventKind::DamageDealt(DamageEvent {
        results: Vec::new(),
        assignments: vec![assignment.clone(), assignment.clone()],
        prevention: vec![],
    });
    let changes = observe(&event);
    let queued = changes
        .iter()
        .find_map(|e| match e {
            MagicEventKind::PendingTriggersChanged { after, .. } => Some(after),
            _ => None,
        })
        .unwrap();
    assert_eq!(queued.len(), 1, "one trigger per creature controller");
    assert_eq!(
        queued[0].origin,
        PendingTriggerOrigin::Inherent(InherentAbilityKind::TakeInitiative(A))
    );
    assert_eq!(
        queued[0].controller, B,
        "the current holder controls its combat trigger"
    );
    let mut noncombat = assignment;
    noncombat.combat = false;
    event.kind = MagicEventKind::DamageDealt(DamageEvent {
        results: Vec::new(),
        assignments: vec![noncombat],
        prevention: vec![],
    });
    assert!(
        observe(&event).is_empty(),
        "noncombat damage is a near miss"
    );
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.player = crate::state::TurnPlayer::Active(B);
    after.step = Some(crate::state::StepKind::Upkeep);
    after.step_ordinal += 1;
    event.kind = MagicEventKind::TurnChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: before.clone(),
        after: after.clone(),
    };
    assert!(!observe(&event).is_empty(), "holder upkeep ventures");
    after.player = crate::state::TurnPlayer::Active(A);
    event.kind = MagicEventKind::TurnChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before,
        after,
    };
    assert!(
        observe(&event).is_empty(),
        "another player's upkeep is a near miss"
    );
    event.kind = MagicEventKind::ParticipationChanged {
        game: engine.state.active_game_id(),
        player: B,
        before: crate::state::PlayerParticipation::Playing,
        after: crate::state::PlayerParticipation::Left {
            event: event.sequence,
        },
    };
    let changes = observe(&event);
    assert!(changes.iter().any(|e| matches!(e, MagicEventKind::PlayerDesignationsChanged {player, after, ..} if *player == A && after.iter().any(|d| d.kind == crate::state::initiative::DESIGNATION))), "the active player takes initiative when the holder leaves");
}

fn finish_throne_route(engine: &mut MagicEngine, driver: &mut Driver) {
    combat_transfer(engine, driver);
    let choice = venture(engine, driver);
    driver.commit(
        engine,
        A,
        choice
            .choose(crate::VentureOption::Room(
                vizier_content_magic::dungeon::DungeonRoomId(6),
            ))
            .unwrap(),
    );
    driver.resolve(engine);
    advance_to(engine, driver, 8);
    driver.resolve(engine);
    let bear = engine
        .creatures()
        .into_iter()
        .find(|id| engine.card_definition(*id) == engine.pack.id_for_oracle(test_support::BEARS))
        .unwrap();
    driver.restored.clear();
    test_support::move_to_zone(
        engine,
        bear,
        crate::state::ZoneKind::Library,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    advance_to(engine, driver, 9);
    driver.pass_holder(engine);
    let outcome = driver.pass_holder(engine);
    let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
        panic!("Throne must select the revealed creature: {outcome:?}");
    };
    engine.validate_in_flight().expect("Throne native cursor");
    let rebuilt = super::resolution_evaluation::rebuild_object_group_prefix(
        engine,
        engine.in_flight.as_ref().unwrap().subject.object(),
        A,
        choice.kind,
        &[],
    )
    .expect("Throne rebuild")
    .0;
    assert_eq!(
        Some(rebuilt),
        engine.in_flight.as_ref().unwrap().evaluation,
        "Throne prefix is independently derivable"
    );
    assert_recipient_roots(engine);
    driver.checkpoint(engine);
    let command = choice.choose(vec![choice.candidates[0]]).unwrap();
    driver.commit(engine, A, command);
    let entered = engine
        .creatures()
        .into_iter()
        .find(|id| engine.card_definition(*id) == engine.pack.id_for_oracle(test_support::BEARS))
        .unwrap();
    let characteristics = engine
        .rules_query()
        .current_characteristics(entered)
        .unwrap();
    assert_eq!(characteristics.power.unwrap().get(), 5);
    let hexproof = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Hexproof")
        .unwrap();
    assert!(characteristics.keywords.contains(&hexproof));
}

fn answer_root_choice(root: &mut MagicEngine) {
    let revealed = root.in_flight.as_ref().and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|evaluation| matches!(evaluation.requests.front(), Some(crate::state::EvaluationRequest::RegionCardMove(request)) if request.revealed_top.is_some()));
    let answer = if let Some(choice) = root.pending_venture_decision() {
        let option = choice
            .options
            .iter()
            .copied()
            .find(|option| {
                matches!(
                    option,
                    crate::VentureOption::Room(vizier_content_magic::dungeon::DungeonRoomId(3 | 6))
                )
            })
            .unwrap_or(choice.options[0]);
        Some((choice.player, choice.choose(option).unwrap()))
    } else if let Some(choice) = root.pending_object_choice_decision() {
        Some((choice.player, choice.choose(choice.candidates[0]).unwrap()))
    } else if let Some(choice) = root.pending_object_group_decision() {
        let selected = choice
            .candidates
            .iter()
            .take(choice.minimum as usize)
            .copied()
            .collect();
        Some((choice.player, choice.choose(selected).unwrap()))
    } else {
        None
    };
    if let Some((player, command)) = answer {
        let cursor = root.in_flight.as_ref().unwrap();
        let meta = super::MagicCommandMeta {
            actor: vizier_core::ActorId(u64::from(player.0)),
            player,
            ..cursor.meta
        };
        let outcome = root.submit(meta, command);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "recipient answers initiative continuation: {outcome:?}"
        );
        if revealed {
            let hexproof = root
                .pack
                .catalog()
                .registries
                .keywords
                .id_for("Hexproof")
                .unwrap();
            assert!(root.creatures().into_iter().any(|object| {
                root.rules_query()
                    .current_characteristics(object)
                    .is_ok_and(|current| {
                        current.power.is_some_and(|power| power.get() == 5)
                            && current.keywords.contains(&hexproof)
                    })
            }));
        }
    }
}

fn combat_transfer(engine: &mut MagicEngine, driver: &mut Driver) {
    use crate::state::{
        DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind, ObjectReference,
    };
    let creature = engine
        .creatures()
        .into_iter()
        .find(|id| engine.owner(*id) == Some(A))
        .unwrap();
    let event = MagicEventKind::DamageDealt(DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(creature),
            combat: true,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: engine.state.active_game_id(),
                player: B,
                amount: 1.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: vec![],
    });
    driver.restored.clear();
    let starter = engine.priority_starter();
    let meta = driver.meta(engine, starter);
    let outcome = engine.commit_with_state_based(
        meta,
        RulesSource::Rule(crate::state::initiative::RULE),
        vec![event],
        starter,
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "combat trigger: {outcome:?}"
    );
    driver.next_command += 1;
    let query = engine.rules_query();
    assert!(
        matches!(&query.object(engine.stack_objects()[0]).unwrap().role, ObjectRole::InherentAbility(ability) if ability.controller == B && ability.kind == InherentAbilityKind::TakeInitiative(A))
    );
    driver.checkpoint(engine);
    driver.pass_holder(engine);
    let outcome = driver.pass_holder(engine);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "initiative transfer: {outcome:?}"
    );
    assert_eq!(crate::state::initiative::holder(&engine.state), Ok(Some(A)));
}
