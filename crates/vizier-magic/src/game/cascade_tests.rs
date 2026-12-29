//! End-to-end generic subjects, including serialization of the pending choice.
use crate::game::test_support::Driver;
use crate::game::{MagicCommand, MagicEngine};
use crate::state::{MagicEventKind, ManaExpiry, ManaKind, ManaUnit, ObjectReference, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{CheckedI64, EventSeq, MatchId, PlayerId};

fn setup(variable_hit: bool) -> (MagicEngine, Driver) {
    setup_with_hit(variable_hit, None, true)
}

fn setup_with_hit(
    variable_hit: bool,
    hit: Option<&str>,
    include_library: bool,
) -> (MagicEngine, Driver) {
    let cost = if variable_hit { "{X}{1}" } else { "{1}{G}" };
    let cards = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000000c81","name":"Generic Cascade Spell","layout":"normal","mana_cost":"{{4}}","type_line":"Creature — Bear","oracle_text":"Cascade","power":"2","toughness":"2"}}
{{"oracle_id":"00000000-0000-4000-8000-000000000c82","name":"Generic Cascade Hit","layout":"normal","mana_cost":"{cost}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}}
{{"oracle_id":"00000000-0000-4000-8000-000000000c83","name":"Generic Equal Spell","layout":"normal","mana_cost":"{{4}}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}}
{{"oracle_id":"00000000-0000-4000-8000-000000000c84","name":"Generic Cascade Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}
{{"oracle_id":"00000000-0000-4000-8000-000000000c86","name":"Generic Untouched Spell","layout":"normal","mana_cost":"{{1}}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}}"#
    );
    let cards = cards
        .lines()
        .map(|line| {
            if line.contains("000000000c82") {
                hit.unwrap_or(line)
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let pack = if hit.is_none() {
        crate::game::test_support::node_fixture_pack(&cards)
    } else {
        CardPack::from_json_lines(&cards).unwrap()
    };
    let positions = [
        ("Generic Cascade Spell", ZoneKind::Hand),
        ("Generic Untouched Spell", ZoneKind::Library),
        ("Generic Cascade Hit", ZoneKind::Library),
        ("Generic Equal Spell", ZoneKind::Library),
        ("Generic Cascade Land", ZoneKind::Library),
    ];
    let cards = positions
        .into_iter()
        .filter(|(_, zone)| include_library || *zone != ZoneKind::Library)
        .map(|(name, zone)| PuzzleCard {
            definition: pack
                .id_for_name(name)
                .or_else(|| pack.id_for_name(&format!("{name} // Generic Other")))
                .unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([85; 16]),
        [85; 32],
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
        amount: CheckedI64::new(4),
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

pub(in crate::game) fn cascade_choice_roundtrips_and_casts_for_free_with_recorded_random_bottom() {
    for variable_hit in [false, true] {
        let (mut engine, mut driver) = setup(variable_hit);
        let subject = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: subject },
        );
        assert_eq!(engine.stack_objects().len(), 2, "trigger above its spell");
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        let choice = engine
            .pending_object_choice_decision()
            .expect("cascade cast choice");
        assert_eq!(choice.candidates.len(), 1);
        let hit = choice.candidates[0];
        assert_eq!(
            engine.card_definition(hit),
            engine.pack.id_for_name("Generic Cascade Hit")
        );
        assert!(engine.player(PlayerId(1)).unwrap().mana.is_empty());
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Exile, None))
                .len(),
            3
        );
        driver.checkpoint(&engine);
        driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                object: hit,
            },
        );
        assert_eq!(
            engine.stack_objects().len(),
            2,
            "hit cast above the original spell"
        );
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Exile, None))
                .is_empty()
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
        let library = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))));
        assert_eq!(library.len(), 3);
        assert_eq!(
            engine.card_definition(*library.last().unwrap()),
            engine.pack.id_for_name("Generic Untouched Spell")
        );
        driver.resolve(&mut engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.creatures().len(), 2);
    }
    let (mut engine, mut driver) = setup_with_hit(false, None, false);
    let subject = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: subject },
    );
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(engine.creatures().len(), 1);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .is_empty()
    );
}

pub(in crate::game) fn cascade_limits_the_selected_face_and_preserves_its_choice() {
    for (layout, front_cost, other_cost, expect_choice) in [
        ("modal_dfc", "{2}", "{3}", true),
        ("modal_dfc", "{2}", "{4}", false),
        ("adventure", "{2}", "{3}", true),
        ("adventure", "{2}", "{4}", false),
        ("split", "{1}", "{2}", true),
    ] {
        let spell_type = if layout == "modal_dfc" {
            "Creature — Bear"
        } else if layout == "adventure" {
            "Sorcery — Adventure"
        } else {
            "Sorcery"
        };
        let front_type = if layout == "split" {
            "Sorcery"
        } else {
            "Creature — Bear"
        };
        let front_text = if layout == "split" {
            "Target player draws a card."
        } else {
            ""
        };
        let other_text = if layout == "modal_dfc" {
            ""
        } else {
            "Target player draws a card."
        };
        let card_name = if layout == "split" {
            "Generic Cascade Hit // Generic Other"
        } else {
            "Generic Cascade Hit"
        };
        let hit = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000000c82","name":"{card_name}","layout":"{layout}","card_faces":[{{"name":"Generic Cascade Hit","mana_cost":"{front_cost}","type_line":"{front_type}","oracle_text":"{front_text}","power":"2","toughness":"2"}},{{"name":"Generic Other","mana_cost":"{other_cost}","type_line":"{spell_type}","oracle_text":"{other_text}","power":"2","toughness":"2"}}]}}"#
        );
        let (mut engine, mut driver) = setup_with_hit(false, Some(&hit), true);
        let subject = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: subject },
        );
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        let choice = engine.pending_object_choice_decision().unwrap();
        let hit = choice.candidates[0];
        driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
        let mut outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                object: hit,
            },
            String::new(),
        );
        if expect_choice {
            let crate::game::MagicOutcome::SuspendedModes(choice) = outcome else {
                panic!("face choice: {outcome:?}");
            };
            let view = engine.project(PlayerId(1)).mode.unwrap();
            assert_eq!(view.prompt, "Choose a spell face");
            assert!(!view.cancelable);
            assert_eq!(view.labels.len(), 2);
            engine.validate_in_flight().unwrap_or_else(|error| {
                panic!(
                    "{layout} {front_cost}/{other_cost}: {error:?}, cursor {:?}",
                    engine.in_flight
                )
            });
            driver.checkpoint(&engine);
            outcome = driver.submit(
                &mut engine,
                PlayerId(1),
                MagicCommand::ChooseModes {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    modes: vec![crate::state::ModeId(70_285_002)],
                },
                String::new(),
            );
        }
        if let crate::game::MagicOutcome::Suspended(targets) = &outcome {
            let groups = vec![crate::game::TargetSelection {
                group_id: targets.groups[0].id,
                targets: vec![crate::game::Target::Player(PlayerId(1))],
                divisions: Vec::new(),
            }];
            let cursor = engine.in_flight.as_ref().unwrap();
            let crate::game::in_flight::InFlightStage::Targets {
                choices,
                groups: actual,
            } = &cursor.stage
            else {
                panic!("targets");
            };
            let expected =
                engine.legal_target_groups_for_subject_with_choices(cursor.subject, choices);
            assert_eq!(
                *actual, expected,
                "{layout}: {choices:?}, face {:?}",
                cursor.cast_face
            );
            let command = MagicCommand::ChooseTargets {
                decision_id: targets.id,
                decision_revision: targets.expected_revision,
                groups,
            };
            engine.validate_in_flight().unwrap_or_else(|error| {
                panic!(
                    "{layout} {front_cost}/{other_cost}: {error:?}, cursor {:?}",
                    engine.in_flight
                )
            });
            driver.checkpoint(&engine);
            outcome = driver.submit(&mut engine, PlayerId(1), command, String::new());
        }
        assert!(
            matches!(outcome, crate::game::MagicOutcome::Committed(_)),
            "free face cast: {outcome:?}"
        );
        driver.next_command += 1;
        let spell = *engine.stack_objects().last().unwrap();
        let definition = engine.card_definition(spell).unwrap();
        let card = engine.pack.catalog().card(definition).unwrap();
        let expected_face = card.faces[usize::from(expect_choice)];
        for viewer in [PlayerId(1), PlayerId(2)] {
            let view = engine.project(viewer);
            assert_eq!(
                view.stack.last().unwrap().split_face_index,
                (layout == "split").then_some(u32::from(expect_choice))
            );
        }
        assert_eq!(
            engine
                .state
                .active_object(spell)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .face
                .face,
            expected_face
        );
        engine.validate_in_flight().unwrap_or_else(|error| {
            panic!(
                "{layout} {front_cost}/{other_cost}: {error:?}, cursor {:?}",
                engine.in_flight
            )
        });
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        driver.resolve(&mut engine);
    }
}

#[test]
fn each_printed_cascade_triggers_and_resolves_independently() {
    let player = PlayerId(1);
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000c88","name":"Repeated Cascade","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"Cascade, cascade","keywords":["Cascade"],"power":"2","toughness":"2"}"#;
    let pack = crate::game::test_support::node_fixture_pack(source);
    let definition = pack.id_for_name("Repeated Cascade").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([84; 16]),
        [84; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: player,
                zone: ZoneKind::Hand,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    crate::game::test_support::assert_recipient_roots(&engine);
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[0];
    driver.commit(&mut engine, player, MagicCommand::CastSpell { object });
    let order = engine
        .pending_trigger_order_decision()
        .expect("two cascade triggers");
    assert_eq!(order.candidates.len(), 2);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        order.player,
        order.choose(order.candidates.clone()).unwrap(),
    );
    for remaining in [3, 2, 1] {
        assert_eq!(engine.stack_objects().len(), remaining);
        crate::game::test_support::assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
    }
    assert_eq!(engine.creatures().len(), 1);
    crate::game::test_support::assert_recipient_roots(&engine);
}

/// A standing grant belongs to the spell that was actually cast. Only the
/// controller's Sliver spell receives it; a non-Sliver and an opponent's
/// Sliver do not. The mana is produced through the ordinary mana action.
#[test]
fn standing_cascade_grant_follows_the_cast_spell_and_controller() {
    use crate::game::ManaAbilityActivation;

    let cards = r#"{"oracle_id":"00000000-0000-4000-8000-000000000ca1","name":"The First Sliver","layout":"normal","mana_cost":"{W}{U}{B}{R}{G}","type_line":"Legendary Creature — Sliver","oracle_text":"Cascade\nSliver spells you cast have cascade.","keywords":["Cascade"],"power":"7","toughness":"7"}
{"oracle_id":"00000000-0000-4000-8000-000000000ca2","name":"Metallic Sliver","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Sliver","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000ca3","name":"Ornithopter","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Thopter","oracle_text":"Flying","keywords":["Flying"],"power":"0","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000000ca4","name":"Wastes","layout":"normal","type_line":"Basic Land","oracle_text":"{T}: Add {C}."}"#;
    for (source_controller, name, expected) in [
        (PlayerId(1), "Metallic Sliver", 2),
        (PlayerId(2), "Metallic Sliver", 1),
        (PlayerId(1), "Ornithopter", 1),
    ] {
        let player = PlayerId(1);
        let pack = crate::game::test_support::node_fixture_pack(cards);
        let entries = [
            ("The First Sliver", source_controller, ZoneKind::Battlefield),
            (name, player, ZoneKind::Hand),
            ("Wastes", player, ZoneKind::Battlefield),
        ];
        let cards = entries
            .into_iter()
            .map(|(name, owner, zone)| PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([86; 16]),
            [86; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        crate::game::test_support::assert_recipient_roots(&engine);
        if name == "Metallic Sliver" {
            let land_definition = engine.pack.id_for_name("Wastes");
            let land = engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|object| engine.card_definition(*object) == land_definition)
                .unwrap();
            driver.commit(
                &mut engine,
                player,
                MagicCommand::ActivateManaAbility {
                    activation: ManaAbilityActivation {
                        source: land,
                        ability_ordinal: 0,
                        mana_kind: None,
                        sacrifice: None,
                        counters_removed: None,
                    },
                },
            );
        }
        let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[0];
        driver.commit(&mut engine, player, MagicCommand::CastSpell { object });
        assert_eq!(
            engine.stack_objects().len(),
            expected,
            "{name}, source {source_controller:?}"
        );
        crate::game::test_support::assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
    }
}
