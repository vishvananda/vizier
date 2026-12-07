use super::*;

const RING: &str = "00000000-0000-4000-8000-000000000241";

fn cards() -> String {
    format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000241","name":"Any Draw Ring","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"{2}, {T}, Discard the last card you drew this turn: Draw a card.","keywords":[],"produced_mana":null}"#,
    )
}

#[test]
fn last_drawn_cost_requires_and_discards_the_still_held_card() {
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield(MatchId(*b"last-drawn-cost1"), &cards(), &[RING], &[BEARS]);
    let ring = first[0];
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());

    let activate = || MagicCommand::ActivateAbility {
        activation: crate::AbilityActivation {
            source: ring,
            ability_ordinal: 0,
        },
    };
    driver.rejected(
        &mut engine,
        PlayerId(1),
        activate(),
        CommandRejection::CannotPay,
    );

    let draw = crate::game::draw::next_card_event(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        PlayerId(1),
    )
    .expect("draw event")
    .expect("card to draw");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(driver.next_command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(997)),
        vec![draw],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    let drawn = *engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .last()
        .expect("drawn card");

    driver.commit(&mut engine, PlayerId(1), activate());
    assert!(
        !engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .contains(&drawn)
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert!(matches!(
        &engine.state.objects().get(ring).expect("ring").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
}
