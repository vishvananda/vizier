use super::super::evaluator::{DestroySelection, EvaluationError, ProgramEffect, RuntimeQueries};
use super::*;

fn commit_events(engine: &mut MagicEngine, driver: &mut Driver, events: Vec<MagicEventKind>) {
    let outcome = engine.commit(
        driver.meta(engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(998)),
        events,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
}

fn selected_history(
    engine: &MagicEngine,
    candidates: &[ObjectId],
    blocker: ObjectId,
    maximum: u16,
) -> Result<Vec<super::super::evaluator::ProgramEffect>, super::super::evaluator::EvaluationError> {
    use super::super::evaluator::{RuntimeValue, evaluate};
    use vizier_rules::{
        ActionKind, Capability, Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
    };
    let objects = Register::new(0, ValueType::ObjectSet);
    let source = Register::new(1, ValueType::Object);
    let selected = Register::new(2, ValueType::ObjectSet);
    let regenerate = Register::new(3, ValueType::Bool);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects, source],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]
        .into(),
        operations: vec![
            Operation::Select {
                out: selected,
                selector: SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
                inputs: vec![objects, source],
                maximum,
            },
            Operation::ConstBool {
                out: regenerate,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: vec![selected, regenerate],
                continuation_slot: None,
                item_bound: maximum,
            },
            Operation::Return,
        ],
    };
    evaluate(
        &engine.rules_query(),
        engine.pack.ruleset(),
        &program,
        vec![
            RuntimeValue::ObjectSet(
                candidates
                    .iter()
                    .copied()
                    .map(ObjectReference::Live)
                    .collect(),
            ),
            RuntimeValue::Object(ObjectReference::Live(blocker)),
        ],
    )
}

#[test]
fn combat_opponents_are_current_assignments_in_both_directions() {
    let (mut engine, _, mut driver, attackers, blockers) =
        setup_battlefield(MatchId(*b"combat-pair-now!"), CARDS, &[BEARS], &[BEARS]);
    let attacker = attackers[0];
    let blocker = blockers[0];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
    let opponents = |engine: &MagicEngine, object| {
        engine.rules_query().related_objects(
            &ObjectReference::Live(object),
            vizier_rules::ObjectRelationKind::CombatOpponent,
        )
    };
    assert_eq!(
        opponents(&engine, attacker),
        Some(vec![ObjectReference::Live(blocker)])
    );
    assert_eq!(
        opponents(&engine, blocker),
        Some(vec![ObjectReference::Live(attacker)])
    );

    let removal = super::super::regeneration::combat_without(
        engine.rules_query(),
        blocker,
        &mut super::super::regeneration::CombatProgress::new(),
    )
    .unwrap();
    commit_events(&mut engine, &mut driver, vec![removal]);
    assert_eq!(opponents(&engine, attacker), Some(Vec::new()));
    assert_eq!(opponents(&engine, blocker), Some(Vec::new()));
    let history = |subject| {
        engine.rules_query().related_objects(
            &ObjectReference::Live(subject),
            vizier_rules::ObjectRelationKind::CombatOpponentThisTurn,
        )
    };
    assert_eq!(
        history(attacker),
        Some(vec![ObjectReference::Live(blocker)])
    );
    assert_eq!(
        history(blocker),
        Some(vec![ObjectReference::Live(attacker)])
    );
    crate::game::test_support::assert_recipient_roots(&engine);
}

fn check_repeated_block_history(engine: &MagicEngine) {
    use crate::game::combat_opponents::{MARKER, record};
    use crate::state::DesignationOccurrenceId;

    let mut staged = engine.clone();
    let mut combat = engine.active_flow().combat.clone().unwrap();
    let player = combat.blockers[0].controller;
    let game = staged
        .state
        .instances
        .get_mut(staged.state.root_game)
        .unwrap();
    let records = &mut game.players.get_mut(&player).unwrap().designations;
    // The second pair has only a prior-turn record. Its ID still counts,
    // and declaring that pair twice must allocate exactly one new ID.
    let second = records
        .iter_mut()
        .filter(|record| record.kind == MARKER)
        .nth(1)
        .unwrap();
    let crate::state::Duration::UntilEndOfTurn(turn) = &mut second.duration else {
        panic!("expected a turn-scoped pair");
    };
    turn.turn.0 = turn.turn.0.wrapping_sub(1);
    second.id = DesignationOccurrenceId(40);
    let extra_blocker = combat.blockers[1].clone();
    combat.blockers.push(extra_blocker);
    let events = record(&staged, &combat).unwrap();
    let [MagicEventKind::PlayerDesignationsChanged { before, after, .. }] = events.as_slice()
    else {
        panic!("expected one history update");
    };
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(&after[..before.len()], before);
    assert_eq!(after.last().unwrap().id, DesignationOccurrenceId(41));
    let game = staged
        .state
        .instances
        .get_mut(staged.state.root_game)
        .unwrap();
    let records = &mut game.players.get_mut(&player).unwrap().designations;
    records.clone_from(after);
    records.last_mut().unwrap().id = DesignationOccurrenceId(u64::MAX);
    assert!(record(&staged, &combat).unwrap().is_empty());
    combat.blockers[0].blocker = ObjectId::from_parts(99, 1);
    assert_eq!(
        record(&staged, &combat),
        Err(crate::game::EngineFault::ProgramEvaluation)
    );
}

#[test]
fn blocker_history_survives_removal_retirement_and_replay() {
    super::super::combat_casting_restriction::tests::attacked_history_survives_departure_checkpoint_and_both_recipient_roots();
    super::super::combat_casting_restriction::tests::empty_attack_and_planeswalker_defender_do_not_attack_the_player();
    let (mut engine, initial, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"block-history-01"),
        CARDS,
        &[BEARS],
        &[BEARS, BEARS],
    );
    let attacker = attackers[0];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: blockers
                .iter()
                .map(|blocker| BlockAssignment {
                    blocker: *blocker,
                    attacker,
                })
                .collect(),
        },
    );
    check_repeated_block_history(&engine);
    assert_eq!(
        engine.active_flow().combat.as_ref().unwrap().attackers[0]
            .blockers_seen
            .len(),
        2
    );
    let removal = super::super::regeneration::combat_without(
        engine.rules_query(),
        blockers[1],
        &mut super::super::regeneration::CombatProgress::new(),
    )
    .unwrap();
    commit_events(&mut engine, &mut driver, vec![removal]);
    assert_eq!(
        selected_history(&engine, &[attacker], blockers[0], 1),
        Ok(vec![ProgramEffect::Destroy {
            selection: DestroySelection::Objects(Vec::new()),
            regeneration_allowed: true
        },])
    );
    assert_eq!(
        selected_history(&engine, &[attacker, blockers[1]], blockers[0], 1),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 2,
            maximum: 1
        })
    );
    assert_eq!(
        engine.active_flow().combat.as_ref().unwrap().blockers.len(),
        1
    );
    assert_eq!(
        engine.rules_query().object_was_blocked_only_by_this_combat(
            &ObjectReference::Live(attacker),
            &ObjectReference::Live(blockers[0])
        ),
        Some(false)
    );

    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            blockers[1],
            engine.state.root_game,
            engine.location(ZoneKind::Graveyard, Some(PlayerId(2))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let retired = batch.transitions[0].last_known.id;
    commit_events(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    let history = &engine.active_flow().combat.as_ref().unwrap().attackers[0].blockers_seen;
    assert_eq!(
        *history,
        [
            ObjectReference::Live(blockers[0]),
            ObjectReference::LastKnown(retired)
        ]
        .into()
    );
    assert_eq!(
        engine.rules_query().object_was_blocked_only_by_this_combat(
            &ObjectReference::Live(attacker),
            &ObjectReference::Live(blockers[0])
        ),
        Some(false)
    );
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("history checkpoint");
    let related = |reference| {
        restored.rules_query().related_objects(
            &reference,
            vizier_rules::ObjectRelationKind::CombatOpponentThisTurn,
        )
    };
    assert_eq!(
        related(ObjectReference::LastKnown(retired)),
        Some(vec![ObjectReference::Live(attacker)])
    );
    assert_eq!(
        related(ObjectReference::Live(attacker)),
        Some(vec![ObjectReference::Live(blockers[0])])
    );
    // The retired blocker is bound as a snapshot in public order, never
    // omitted, and the restored engine names it the same way.
    let graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("graph with a retired blocker");
    let seen = &graph.combat.as_ref().expect("combat").attackers[0].blockers_seen;
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen.iter()
            .filter(|reference| {
                matches!(reference, crate::SemanticObjectReference::Snapshot(_))
            })
            .count(),
        1,
        "the retired blocker is a snapshot: {seen:?}"
    );
    assert_eq!(restored.semantic_reference_graph(PlayerId(1)), Ok(graph));
    assert_eq!(restored.state, engine.state);
    assert_eq!(
        selected_history(&restored, &[attacker], blockers[0], 1),
        selected_history(&engine, &[attacker], blockers[0], 1),
        "restored rules must remember the departed second blocker"
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn combat_event_cannot_forget_or_invent_blocker_history() {
    let (mut engine, _, mut driver, attacker, blocker) =
        setup_two_bears(MatchId(*b"block-history-02"));
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
    assert_eq!(
        engine.rules_query().object_was_blocked_only_by_this_combat(
            &ObjectReference::Live(attacker),
            &ObjectReference::Live(blocker)
        ),
        Some(true)
    );
    let before = engine.active_flow().combat.clone();
    assert_eq!(
        selected_history(&engine, &[attacker], blocker, 1),
        Ok(vec![ProgramEffect::Destroy {
            selection: DestroySelection::Objects(vec![ObjectReference::Live(attacker)]),
            regeneration_allowed: true
        },])
    );
    for forget in [true, false] {
        let mut after = before.clone().unwrap();
        if forget {
            after.blockers.clear();
            after.attackers[0].blockers_seen.clear();
        } else {
            after.attackers[0]
                .blockers_seen
                .insert(ObjectReference::Live(attacker));
        }
        let original = engine.state.clone();
        let outcome = engine.commit(
            driver.meta(&engine, PlayerId(1)),
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::CombatChanged {
                game: engine.state.root_game,
                flow: engine.active_flow_id(),
                before: before.clone(),
                after: Some(after),
            }],
        );
        assert!(
            !matches!(outcome, MagicOutcome::Committed(_)),
            "{outcome:?}"
        );
        assert_eq!(engine.state, original, "rejected history update is atomic");
    }
}

#[test]
fn source_blocks_trigger_fires_once_for_multiple_blocking_pairs() {
    const DWARF: &str = "00000000-0000-4000-8000-000000000195";
    const ORC: &str = "00000000-0000-4000-8000-000000000196";
    crate::game::delayed_destruction::combat_role_capture::tests::blocked_attacker_captures_its_own_defender_in_multiplayer();
    super::flanking::blocking_origin_and_captured_subject_control_flanking();
    super::flanking::immune_blocker_and_defensive_flanker_do_not_trigger();
    let cards = format!(
        "{}\n{}",
        CARDS,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000194","name":"Unsteady Sentinel","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Giant","oracle_text":"This creature can block an additional creature each combat.\nWhenever this creature blocks, flip a coin. If you lose the flip, remove this creature from combat and tap it.","power":"3","toughness":"6","keywords":[],"produced_mana":null}"#
    );
    let (mut engine, initial, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"block-history-03"),
        &cards,
        &[BEARS, BEARS],
        &["00000000-0000-4000-8000-000000000194"],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: attackers
                .iter()
                .map(|attacker| BlockAssignment {
                    blocker: blockers[0],
                    attacker: *attacker,
                })
                .collect(),
        },
    );
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "one start-blocking event, not two pair events"
    );
    let mut put_blocking = engine.active_flow().combat.clone().unwrap();
    put_blocking.blockers[0].origin = crate::state::BlockOrigin::PutBlocking;
    assert!(
        super::super::delayed_destruction::combat_block_triggers(
            &engine,
            &put_blocking,
            engine.state.next_event,
        )
        .unwrap()
        .is_empty(),
        "entering already blocking is not becoming a blocker (CR 509.3a)"
    );
    for attacker in attackers {
        assert_eq!(
            engine.rules_query().object_was_blocked_only_by_this_combat(
                &ObjectReference::Live(attacker),
                &ObjectReference::Live(blockers[0])
            ),
            Some(true)
        );
    }
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    assert_eq!(restored.state, engine.state);
    driver.pass_window(&mut engine);
    driver.call_heads(&mut engine);
    assert_eq!(
        engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter(|event| matches!(event.kind, MagicEventKind::CalledCoinFlip(_)))
            .count(),
        1
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
    let cards = format!(
        "{}\n{}\n{}",
        CARDS,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000195","name":"Generic Dwarven Guard","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Dwarf Soldier","oracle_text":"Whenever this creature blocks or becomes blocked by one or more Orcs, this creature gets +0/+2 until end of turn.","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000196","name":"Generic Orc","layout":"normal","mana_cost":"{R}","type_line":"Creature — Orc","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#
    );
    let (mut engine, _, mut driver, attackers, blockers) =
        setup_battlefield(MatchId(*b"dwarf-grouped-01"), &cards, &[DWARF], &[ORC, ORC]);
    let attacker = attackers[0];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: blockers
                .iter()
                .map(|blocker| BlockAssignment {
                    blocker: *blocker,
                    attacker,
                })
                .collect(),
        },
    );
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "one source event satisfies the one-or-more-Orcs condition"
    );
}
