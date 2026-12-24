use super::*;

fn declare(engine: &mut MagicEngine, driver: &mut Driver, attackers: Vec<ObjectId>) {
    driver.enter_attack_declaration(engine);
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: vec![],
            attackers,
            defender: PlayerId(2),
            bands: vec![],
        },
    );
}

#[test]
fn empty_combat_skips_blockers_and_damage_but_keeps_both_priority_windows() {
    let (mut engine, initial, mut driver, _, _) = setup_two_bears(MatchId(*b"empty-combat-001"));
    declare(&mut engine, &mut driver, vec![]);
    let ordinal = engine.active_flow().turn.step_ordinal;
    assert_eq!(
        engine.active_flow().turn.step,
        Some(StepKind::DeclareAttackers)
    );
    assert!(matches!(
        engine.active_flow().priority,
        PriorityState::Window { .. }
    ));
    assert!(!engine.active_flow().combat.as_ref().unwrap().had_attackers);
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::EndOfCombat));
    assert_eq!(engine.active_flow().turn.step_ordinal, ordinal + 1);
    assert!(matches!(
        engine.active_flow().priority,
        PriorityState::Window { .. }
    ));
    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.phase, PhaseKind::PostcombatMain);
    assert!(engine.active_flow().combat.is_none());
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn removed_declared_or_entered_attackers_do_not_skip_later_combat_steps() {
    for entered in [false, true] {
        let (mut engine, initial, mut driver, attacker, _) =
            setup_two_bears(MatchId(*b"empty-combat-002"));
        declare(
            &mut engine,
            &mut driver,
            if entered { vec![] } else { vec![attacker] },
        );
        if entered {
            let kinds = super::super::ninjutsu::enter_attacking(
                &engine.state,
                &engine.pack,
                &engine.characteristic_rules,
                attacker,
                &crate::state::AttackingEntry {
                    controller: PlayerId(1),
                    defender: crate::state::TargetRef::Player(PlayerId(2)),
                    defending_player: PlayerId(2),
                },
            )
            .unwrap();
            assert!(matches!(
                history_outcome(&mut engine, kinds, 1001),
                MagicOutcome::Committed(_)
            ));
        }
        move_to_zone(
            &mut engine,
            attacker,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            1002,
        );
        let combat = engine.active_flow().combat.as_ref().unwrap();
        assert!(combat.attackers.is_empty());
        assert!(combat.had_attackers);
        driver.checkpoint(&engine);
        driver.pass_window(&mut engine);
        assert_eq!(
            engine.active_flow().turn.step,
            Some(StepKind::DeclareBlockers)
        );
        driver.commit(
            &mut engine,
            PlayerId(2),
            MagicCommand::DeclareBlockers { blocks: vec![] },
        );
        driver.pass_window(&mut engine);
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::CombatDamage));
        driver.pass_window(&mut engine);
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::EndOfCombat));
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            engine.state
        );
    }
}

fn history_outcome(
    engine: &mut MagicEngine,
    kinds: Vec<MagicEventKind>,
    command: u64,
) -> MagicOutcome {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision(),
        origin: crate::CommandOrigin::System,
    };
    engine.commit(meta, RulesSource::Rule(RuleTag(999)), kinds)
}

#[test]
fn replay_rejects_erased_attack_history_and_rolls_back() {
    let (mut engine, _, mut driver, attacker, _) = setup_two_bears(MatchId(*b"empty-combat-003"));
    declare(&mut engine, &mut driver, vec![attacker]);
    move_to_zone(
        &mut engine,
        attacker,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1002,
    );
    let initial = engine.state.clone();
    let before = engine.active_flow().combat.clone();
    let mut after = before.clone();
    after.as_mut().unwrap().had_attackers = false;
    let kind = MagicEventKind::CombatChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: before.map(Box::new),
        after: after.map(Box::new),
    };
    assert!(matches!(
        history_outcome(&mut engine, vec![kind], 1003),
        MagicOutcome::Faulted(_)
    ));
    assert_eq!(engine.state, initial);
}
