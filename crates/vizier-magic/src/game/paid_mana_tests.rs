use super::*;
use crate::game::test_support::{BEARS, CARDS, FOREST, move_to_zone, object_in, setup_battlefield};
use crate::state::{ManaExpiry, ManaKind, ManaUnit, ObjectReference, ObjectRole};

const PAID_MANA_SOURCE: &str = "00000000-0000-4000-8000-0000000003a1";
const PAID_MANA_CONSUMER: &str = "00000000-0000-4000-8000-0000000003a2";
const PAID_MANA_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-0000000003a1","name":"Paid Any-Color Source","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{1}, {T}, Pay 1 life: Add one mana of any color.","keywords":[],"produced_mana":["B","G","R","U","W"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-0000000003a2","name":"Green Mana Consumer","layout":"normal","mana_cost":"{G}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1","keywords":[]}"#,
);

pub(super) fn paid_any_color_mana_ability_pays_life_and_adds_selected_mana() {
    let pack = CardPack::from_json_lines(PAID_MANA_CARDS).expect("paid mana pack");
    let source_definition = pack.id_for_oracle(PAID_MANA_SOURCE).expect("source");
    let consumer_definition = pack.id_for_oracle(PAID_MANA_CONSUMER).expect("consumer");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([41; 16]),
        [41; 32],
        pack,
        [
            (p1, vec![source_definition, consumer_definition]),
            (p2, vec![consumer_definition; 2]),
        ],
        2,
    )
    .expect("game");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = true;

    let source = object_in(&engine, Some(p1), ZoneKind::Hand, PAID_MANA_SOURCE);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: source },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));
    let source = object_in(&engine, None, ZoneKind::Battlefield, PAID_MANA_SOURCE);

    assert_eq!(
        engine.submit(
            meta(&engine, p1, 4),
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: Some(ManaKind::Colorless.into()),
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        ),
        MagicOutcome::Rejected(CommandRejection::ManaSourceUnavailable)
    );
    assert_eq!(engine.player(p1).expect("player").life.get(), 20);
    assert!(engine.player(p1).expect("player").mana.is_empty());

    committed(&engine.submit(
        meta(&engine, p1, 5),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: Some(ManaKind::Green.into()),
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    assert_eq!(engine.player(p1).expect("player").life.get(), 19);
    assert_eq!(
        engine.player(p1).expect("player").mana[0].kind,
        ManaKind::Green
    );
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = false;

    let consumer = object_in(&engine, Some(p1), ZoneKind::Hand, PAID_MANA_CONSUMER);
    let outcome = engine.submit(
        meta(&engine, p1, 6),
        MagicCommand::CastSpell { object: consumer },
    );
    committed(&crate::game::test_support::paid(&mut engine, outcome));
    committed(&engine.submit(meta(&engine, p1, 7), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 8), MagicCommand::PassPriority));
    let _consumer = object_in(&engine, None, ZoneKind::Battlefield, PAID_MANA_CONSUMER);
}

pub(super) fn energy_tap_taps_an_untapped_creature_for_its_mana_value() {
    const ENERGY_TAP: &str = "00000000-0000-4000-8000-000000000302";
    const ENERGY_TAP_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000302","name":"Energy Tap","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Tap target untapped creature you control. If you do, add an amount of {C} equal to that creature's mana value.","colors":["U"],"keywords":[],"produced_mana":null}"#;
    const SINK: &str = "00000000-0000-4000-8000-000000000303";
    const SINK_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000303","name":"Generic Energy Tap Sink","layout":"normal","mana_cost":"{2}","type_line":"Instant","oracle_text":"Target creature gets +3/+3 until end of turn.","keywords":[],"produced_mana":null}"#;

    let cards = format!("{CARDS}\n{ENERGY_TAP_CARD}\n{SINK_CARD}");
    let (mut engine, _, mut driver, first, _) = setup_battlefield(
        MatchId(*b"energy-tap-test1"),
        &cards,
        &[BEARS, ENERGY_TAP, SINK],
        &[FOREST],
    );
    let creature = first[0];
    move_to_zone(
        &mut engine,
        first[1],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1,
    );
    move_to_zone(
        &mut engine,
        first[2],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        2,
    );
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .mana = vec![ManaUnit {
        kind: ManaKind::Blue,
        amount: 1_i64.into(),
        source: ObjectReference::Live(creature),
        produced_by: EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    }];

    let energy = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ENERGY_TAP);
    driver.cast_target(&mut engine, PlayerId(1), energy, Target::Object(creature));
    driver.pass_window(&mut engine);
    assert!(matches!(
        engine.state.objects().get(creature).map(|object| &object.role),
        Some(ObjectRole::Permanent(permanent)) if permanent.tapped
    ));
    assert_eq!(
        engine
            .player(PlayerId(1))
            .expect("player")
            .mana
            .iter()
            .filter(|unit| unit.kind == ManaKind::Colorless)
            .map(|unit| unit.amount.get())
            .sum::<i64>(),
        2
    );

    let sink = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SINK);
    driver.cast_target(&mut engine, PlayerId(1), sink, Target::Object(creature));
    driver.pass_window(&mut engine);
    let sink_definition = engine.pack.id_for_oracle(SINK).expect("sink definition");
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .iter()
            .any(|object| engine.card_definition(*object) == Some(sink_definition))
    );

    let cards = format!("{CARDS}\n{ENERGY_TAP_CARD}");
    let (mut engine, _, mut driver, first, _) = setup_battlefield(
        MatchId(*b"energy-tap-test2"),
        &cards,
        &[BEARS, ENERGY_TAP],
        &[FOREST],
    );
    let creature = first[0];
    move_to_zone(
        &mut engine,
        first[1],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1,
    );
    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(creature)
        .expect("creature")
        .role
    else {
        panic!("creature permanent");
    };
    permanent.tapped = true;
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .mana = vec![ManaUnit {
        kind: ManaKind::Blue,
        amount: 1_i64.into(),
        source: ObjectReference::Live(creature),
        produced_by: EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    }];
    let energy = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ENERGY_TAP);
    let command = MagicCommand::CastSpell { object: energy };
    assert_eq!(
        driver.submit(
            &mut engine,
            PlayerId(1),
            command.clone(),
            format!("{command:?} (target query)"),
        ),
        MagicOutcome::Rejected(CommandRejection::NoLegalTargets)
    );
}
