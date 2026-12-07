use super::*;

const CITY: &str = "00000000-0000-4000-8000-000000000411";
const SYLEX: &str = "00000000-0000-4000-8000-000000000412";
const ARN_CREATURE: &str = "00000000-0000-4000-8000-000000000413";
const ATQ_CREATURE: &str = "00000000-0000-4000-8000-000000000414";
const OTHER_CREATURE: &str = "00000000-0000-4000-8000-000000000415";
const ARN_SPELL: &str = "00000000-0000-4000-8000-000000000416";
const OTHER_SPELL: &str = "00000000-0000-4000-8000-000000000417";
const ARN_LAND: &str = "00000000-0000-4000-8000-000000000418";
const CLONE: &str = "00000000-0000-4000-8000-000000000419";

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000411","name":"Generic Bottle","original_set_codes":["ARN"],"layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"Whenever one or more other nontoken permanents with a name originally printed in the Arabian Nights expansion are on the battlefield, their controllers sacrifice them.\nPlayers can't cast spells or play lands with a name originally printed in the Arabian Nights expansion."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000412","name":"Generic Sylex","original_set_codes":["ATQ"],"layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{1}, {T}: Each nontoken permanent with a name originally printed in the Antiquities expansion is sacrificed by its controller."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000413","name":"Arabian Bear","original_set_codes":["ARN"],"layout":"normal","mana_cost":"{1}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000414","name":"Antiquities Bear","original_set_codes":["ATQ"],"layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000415","name":"Later Bear","original_set_codes":["2ED"],"layout":"normal","mana_cost":"{1}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000416","name":"Arabian Insight","original_set_codes":["ARN"],"layout":"normal","mana_cost":"{1}","type_line":"Sorcery","oracle_text":"Take an extra turn after this one."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000417","name":"Later Insight","original_set_codes":["2ED"],"layout":"normal","mana_cost":"{1}","type_line":"Sorcery","oracle_text":"Take an extra turn after this one."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000418","name":"Arabian Camp","original_set_codes":["ARN"],"layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}.","produced_mana":["C"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000419","name":"Generic Clone","layout":"normal","mana_cost":"{1}","type_line":"Creature — Shapeshifter","oracle_text":"You may have this creature enter as a copy of any creature on the battlefield.","power":"0","toughness":"0"}"#,
);

fn engine(cards: &[&str], match_id: MatchId) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("expansion provenance pack");
    let definitions = cards
        .iter()
        .map(|oracle| pack.id_for_oracle(oracle).expect("definition"))
        .collect::<Vec<_>>();
    let mut engine = MagicEngine::new_with_opening_hands(
        match_id,
        [61; 32],
        pack,
        [
            (PlayerId(1), definitions.clone()),
            (PlayerId(2), definitions),
        ],
        cards.len(),
    )
    .expect("engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    engine
}

fn resolve_permanent(engine: &mut MagicEngine, command: &mut u64, oracle: &str) -> ObjectId {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object },
    );
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
    object_in(engine, None, ZoneKind::Battlefield, oracle)
}

fn resolve_copy(
    engine: &mut MagicEngine,
    command: &mut u64,
    oracle: &str,
    target: ObjectId,
) -> ObjectId {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object },
    );
    pass(engine, PlayerId(1), command);
    let outcome = engine.submit(
        meta(engine, PlayerId(2), *command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("copy choice: {outcome:?}");
    };
    committed(&engine.submit(
        meta(engine, PlayerId(1), *command),
        decision.choose(target).expect("copy target"),
    ));
    *command += 1;
    object_in(engine, None, ZoneKind::Battlefield, oracle)
}

fn zone_contains(
    engine: &MagicEngine,
    player: Option<PlayerId>,
    zone: ZoneKind,
    oracle: &str,
) -> bool {
    let definition = engine.pack.id_for_oracle(oracle).expect("definition");
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .any(|object| engine.card_definition(*object) == Some(definition))
}

#[test]
fn city_uses_original_expansion_for_state_and_action_restrictions() {
    let mut engine = engine(
        &[ARN_CREATURE, CLONE, CITY, ARN_SPELL, OTHER_SPELL, ARN_LAND],
        MatchId(*b"expansion-city01"),
    );
    let mut command = 1;
    let arabian = resolve_permanent(&mut engine, &mut command, ARN_CREATURE);
    resolve_copy(&mut engine, &mut command, CLONE, arabian);
    resolve_permanent(&mut engine, &mut command, CITY);
    assert_eq!(engine.stack_objects().len(), 1, "state trigger is waiting");
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);

    assert!(zone_contains(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        ARN_CREATURE,
    ));
    assert!(zone_contains(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        CLONE,
    ));
    assert!(zone_contains(&engine, None, ZoneKind::Battlefield, CITY));

    let arn_spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ARN_SPELL);
    let other_spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, OTHER_SPELL);
    assert!(!engine.can_offer_cast(PlayerId(1), arn_spell));
    assert!(engine.can_offer_cast(PlayerId(1), other_spell));
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), command),
            MagicCommand::CastSpell { object: arn_spell },
        ),
        MagicOutcome::Rejected(CommandRejection::CastTimingRestriction)
    ));
    command += 1;

    let arn_land = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ARN_LAND);
    let arn_land_definition = engine.card_definition(arn_land).expect("land definition");
    assert!(!engine.can_offer_land(PlayerId(1), arn_land_definition));
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), command),
            MagicCommand::PlayLand { object: arn_land },
        ),
        MagicOutcome::Rejected(CommandRejection::LandTiming)
    ));
}

#[test]
fn sylex_sacrifices_matching_nontoken_permanents_simultaneously() {
    let mut engine = engine(
        &[SYLEX, ATQ_CREATURE, OTHER_CREATURE],
        MatchId(*b"expansion-sylex1"),
    );
    let mut command = 1;
    let sylex = resolve_permanent(&mut engine, &mut command, SYLEX);
    resolve_permanent(&mut engine, &mut command, ATQ_CREATURE);
    resolve_permanent(&mut engine, &mut command, OTHER_CREATURE);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: sylex,
                ability_ordinal: 0,
            },
        },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("Sylex resolution: {outcome:?}");
    };
    let sacrifice = batch.events.iter().find_map(|event| match &event.kind {
        MagicEventKind::ZoneChanged(batch)
            if batch.simultaneous && batch.transitions.len() == 2 =>
        {
            Some(batch)
        }
        _ => None,
    });
    assert!(sacrifice.is_some(), "one simultaneous two-object sacrifice");
    assert!(zone_contains(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        SYLEX,
    ));
    assert!(zone_contains(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        ATQ_CREATURE,
    ));
    assert!(zone_contains(
        &engine,
        None,
        ZoneKind::Battlefield,
        OTHER_CREATURE,
    ));
}
