//! Discover uses the shared casting and randomized-bottom owner, including resumes.
use crate::game::test_support::Driver;
use crate::game::{MagicCommand, MagicEngine};
use crate::state::{MagicEventKind, ManaExpiry, ManaKind, ManaUnit, ObjectReference, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{CheckedI64, EventSeq, MatchId, PlayerId};

fn setup(hit_text: &str, hit_cost: &str, ability: bool) -> (MagicEngine, Driver) {
    let text = if ability {
        "When this creature enters, discover 3."
    } else {
        ""
    };
    let cards = [
        ("Generic Discover Subject", "{1}", "Creature — Bear", text),
        ("Generic Discover Untouched", "{1}", "Creature — Bear", ""),
        (
            "Generic Discover Hit",
            hit_cost,
            if hit_text.is_empty() {
                "Creature — Bear"
            } else {
                "Sorcery"
            },
            hit_text,
        ),
        ("Generic Discover Expensive", "{4}", "Creature — Bear", ""),
        ("Generic Discover Land", "", "Basic Land — Forest", ""),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (name, cost, kind, oracle))| {
        serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 570 + index),
            "name": name, "layout": "normal", "mana_cost": cost,
            "type_line": kind, "oracle_text": oracle, "power": "2", "toughness": "2"
        })
        .to_string()
    })
    .collect::<Vec<_>>()
    .join("\n");
    let pack = CardPack::from_json_lines(&cards).unwrap();
    let names = [
        "Generic Discover Subject",
        "Generic Discover Untouched",
        "Generic Discover Hit",
        "Generic Discover Expensive",
        "Generic Discover Land",
    ];
    let cards = names
        .into_iter()
        .enumerate()
        .map(|(index, name)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(1),
            zone: if index == 0 {
                ZoneKind::Hand
            } else {
                ZoneKind::Library
            },
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([57; 16]),
        [57; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let subject = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .mana = vec![ManaUnit {
        kind: ManaKind::Colorless,
        amount: CheckedI64::new(1),
        source: ObjectReference::Live(subject),
        produced_by: EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    }];
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new())
}

fn cast_subject(engine: &mut MagicEngine, driver: &mut Driver) {
    let subject = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: subject },
    );
    driver.pass_holder(engine);
    driver.pass_holder(engine);
}

pub(crate) fn discover_casts_equal_value_or_puts_the_hit_in_hand_after_checkpoint() {
    for cast in [true, false] {
        let (mut engine, mut driver) = setup("", "{3}", true);
        cast_subject(&mut engine, &mut driver);
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        let choice = engine
            .pending_object_choice_decision()
            .expect("discover choice");
        assert_eq!(choice.candidates.len(), 1);
        let hit = choice.candidates[0];
        assert_eq!(
            engine.card_definition(hit),
            engine.pack.id_for_name("Generic Discover Hit")
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Exile, None))
                .len(),
            3
        );
        assert!(engine.player(PlayerId(1)).unwrap().mana.is_empty());
        driver.checkpoint(&engine);
        driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
        let command = if cast {
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                object: hit,
            }
        } else {
            MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
            }
        };
        driver.commit(&mut engine, PlayerId(1), command);
        if cast {
            driver.resolve(&mut engine);
        }
        let destination = engine.location(
            if cast {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Hand
            },
            if cast { None } else { Some(PlayerId(1)) },
        );
        assert!(
            engine
                .objects_in(destination)
                .iter()
                .any(|card| engine.card_definition(*card)
                    == engine.pack.id_for_name("Generic Discover Hit"))
        );
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Exile, None))
                .is_empty()
        );
        let library = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))));
        assert_eq!(library.len(), 3);
        assert_eq!(
            engine.card_definition(*library.last().unwrap()),
            engine.pack.id_for_name("Generic Discover Untouched")
        );
        assert_eq!(
            engine
                .batches
                .iter()
                .flat_map(|batch| &batch.events)
                .filter(|event| matches!(event.kind, MagicEventKind::RandomOutcome(_)))
                .count(),
            1
        );
        assert!(engine.stack_objects().is_empty());
    }
}

pub(crate) fn discover_uncastable_hit_goes_to_hand_and_a_missing_ability_does_nothing() {
    let (mut engine, mut driver) = setup("Destroy target land.", "{3}", true);
    cast_subject(&mut engine, &mut driver);
    driver.resolve(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .any(|card| engine.card_definition(*card)
                == engine.pack.id_for_name("Generic Discover Hit"))
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len(),
        3
    );
    driver.checkpoint(&engine);

    let (mut engine, mut driver) = setup("", "{3}", false);
    let library = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
        .to_vec();
    cast_subject(&mut engine, &mut driver);
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1)))),
        library
    );
    assert!(engine.stack_objects().is_empty());
}
