use super::*;

fn change_keyword(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    target: ObjectId,
    name: &str,
    remove: bool,
) {
    let keyword = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    let id = engine.state.effects().next_ids(1).unwrap()[0];
    let MagicEventKind::EffectCreated(mut effect) = engine.rules_query().keyword_effect(
        id,
        &ObjectReference::Live(target),
        PlayerId(1),
        super::super::query::CORE_SPELL_PROGRAM,
        target,
        keyword,
    ) else {
        panic!("expected keyword effect");
    };
    if remove {
        let EffectKind::Continuous(continuous) = &mut effect.kind else {
            panic!("expected continuous effect");
        };
        continuous.parts[0].operation = super::super::command::REMOVE_KEYWORD_EFFECT;
        continuous.parts[0].capture_range = 0..1;
        effect.captured = vec![TypedValue::KeywordAbility(keyword)];
    }
    let outcome = engine.commit(
        driver.meta(engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::EffectCreated(effect)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
}

#[test]
fn checkpoint_damage_continuation_uses_history_and_current_double_strike() {
    // Losing first strike must not create another hit; gaining it must not
    // erase a regular hit. Gaining double strike can create another hit.
    for (target_index, keyword, remove, expected_life) in [
        (0, "First strike", true, 16),
        (1, "First strike", false, 16),
        (0, "Double strike", false, 14),
    ] {
        let (mut engine, _, mut driver, attackers, _) = setup_battlefield(
            MatchId(*b"checkpoint-hist1"),
            &combat_keyword_cards(),
            &[FIRST_STRIKER, BEARS],
            &[BEARS],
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
            MagicCommand::DeclareBlockers { blocks: vec![] },
        );
        driver.pass_window(&mut engine);
        assert_eq!(
            engine.active_flow().turn.step,
            Some(StepKind::FirstStrikeCombatDamage)
        );
        assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 18);
        change_keyword(
            &mut engine,
            &mut driver,
            attackers[target_index],
            keyword,
            remove,
        );
        assert_eq!(
            engine.object_has_keyword(attackers[target_index], keyword),
            !remove
        );
        let record = engine.serialization_record();
        let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
        let combat = graph.combat.as_ref().unwrap();
        assert_eq!(combat.attackers.len(), 2);
        let damage = combat.damage_step.as_ref().unwrap();
        assert!(damage.first_step_occurred);
        assert_eq!(damage.first_step_non_strikers.len(), 1);
        assert!(
            combat
                .attackers
                .iter()
                .any(|attacker| { damage.first_step_non_strikers.contains(&attacker.attacker) })
        );
        let mut restored =
            MagicEngine::from_serialization_record(engine.pack.clone(), record).unwrap();
        let mut restored_driver = Driver {
            next_command: driver.next_command,
            ..Driver::new()
        };
        assert_eq!(restored.state, engine.state);
        assert_eq!(
            restored.semantic_reference_graph(PlayerId(1)).unwrap(),
            graph
        );
        driver.pass_window(&mut engine);
        restored_driver.pass_window(&mut restored);
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::CombatDamage));
        assert_eq!(
            engine.player(PlayerId(2)).unwrap().life.get(),
            expected_life
        );
        assert_eq!(restored.state, engine.state);
        assert_eq!(restored.batches(), engine.batches());
        assert_eq!(restored.project(PlayerId(1)), engine.project(PlayerId(1)));
    }
}
