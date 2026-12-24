use super::*;
use std::collections::BTreeMap;
use vizier_core::{MatchId, PlayerId};
use vizier_magic::{CardPack, MagicEngine};

fn actions(body: &str) -> Vec<proto::Action> {
    let header = BOLT.split_once("actions {").unwrap().0;
    parse_input(&format!("{header}actions {{ {body} }}"), "game-control.mtg")
        .unwrap()
        .actions
}

fn opening() -> (MagicEngine, Driver) {
    opening_with_players(2)
}

fn opening_with_players(count: u32) -> (MagicEngine, Driver) {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    ));
    let ruleset = vizier_content_magic::default_ruleset().unwrap();
    let cards = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            crate::oracle_fixture_compiler()
                .compile_json_line(line, &ruleset)
                .unwrap()
        })
        .collect();
    let compiled = vizier_content_magic::compile_catalog(
        &ruleset,
        cards,
        None,
        vizier_content_magic::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let pack = CardPack::from_compiled_catalog(
        compiled.catalog,
        compiled.ruleset,
        compiled.canonical_hash,
    )
    .unwrap();
    let land = pack.id_for_name("Mountain").unwrap();
    let mut topology = vizier_magic::state::TopologyDescriptor::standard_two_player(
        [PlayerId(1), PlayerId(2)],
        20.into(),
    );
    topology.players = (1..=count)
        .map(|id| vizier_magic::state::PlayerTopology {
            seat: vizier_magic::state::SeatId(id - 1),
            player: PlayerId(id),
            starting_life: 20.into(),
        })
        .collect();
    let engine = MagicEngine::new_complete_with_topology(
        MatchId([49; 16]),
        [17; 32],
        pack,
        &topology,
        (1..=count)
            .map(|id| (PlayerId(id), vec![land; 12]))
            .collect(),
        3,
    )
    .unwrap();
    let driver = Driver::new(
        ["A", "B", "C", "D"]
            .iter()
            .take(count as usize)
            .enumerate()
            .map(|(index, name)| {
                (
                    (*name).to_owned(),
                    PlayerId(u32::try_from(index).unwrap() + 1),
                )
            })
            .collect(),
        BTreeMap::new(),
    );
    (engine, driver)
}

#[test]
fn concession_adapter_replaces_a_departed_opening_hand_chooser() {
    let (mut engine, mut driver) = opening_with_players(4);
    let actions = actions(
        "A mulligan; B mulligan; C mulligan; D mulligan;
         A mulligan; B mulligan; C keep opening_hand; D keep opening_hand;
         checkpoint; A concede; checkpoint;
         B choose for $opening choice 0 = ordered [1];
         B keep opening_hand;",
    );
    for (index, action) in actions.iter().enumerate() {
        let next = actions
            .get(index + 1)
            .and_then(|action| action.kind.as_ref());
        assert!(matches!(
            driver.execute(&mut engine, action, next).unwrap(),
            ActionStatus::Committed
        ));
        if index == 9 {
            assert_eq!(
                engine.pending_object_group_decision().unwrap().player,
                PlayerId(2)
            );
        }
    }
    assert!(engine.pending_object_group_decision().is_none());
    assert_eq!(
        engine.project(PlayerId(2)).priority.holder,
        Some(PlayerId(2))
    );
    let record = engine.serialization_record();
    assert_eq!(
        MagicEngine::production_replay(record.initial_state, &record.batches).unwrap(),
        *engine.state()
    );
}

#[test]
fn concession_fixtures_execute_through_the_portable_adapter() {
    let mut execute = crate::adapter::fixture_session();
    // Prove adapter routing without priority, during a choice, and with more
    // than two players. The comprehensive suite owns the full turn/deadline
    // fixture matrix and checks its observations, final checkpoint, and replay.
    for source in [
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/01-life/concede-without-priority.mtg"
        )),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/01-life/concede-during-target-choice.mtg"
        )),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/01-life/multiplayer-concession-cleanup.mtg"
        )),
    ] {
        let result = execute(source.as_bytes(), "concession.mtg");
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[test]
fn concession_keeps_the_surviving_players_payment_and_variable_prompts() {
    let mut execute = crate::adapter::fixture_session();
    let cyclone = include_str!(
        "../../../compliance/cases/foundation/01-life/concession-during-resolution-payment.mtg"
    );
    let result = execute(cyclone.as_bytes(), "surviving-payment.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
    let facts = String::from_utf8_lossy(&result.output);
    for expected in [
        "$cyclone.counter[\"wind\"] = 1;",
        "$bears.damage = 1;",
        "$forest.tapped = true;",
    ] {
        assert!(facts.contains(expected), "missing {expected}: {facts}");
    }
    let template = include_str!("../../../compliance/cases/sets/2ED/power-leak.mtg");
    let (setup, original_actions) = template.split_once("actions {").unwrap();
    let first_actions = original_actions.split("A pass priority;").next().unwrap();
    let setup = setup.replace("state {", "state { player C { life = 20; }");
    for leaver in ["A", "C"] {
        let source = format!(
            "{setup} actions {{ {first_actions}
        A pass priority; B pass priority; C pass priority;
        A pass priority; B pass priority; C pass priority;
        B pass priority; C pass priority; A pass priority;
        checkpoint; {leaver} concede; checkpoint; B variables x = 0;
    }}"
        );
        let result = execute(source.as_bytes(), "surviving-variable.mtg");
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let facts = String::from_utf8_lossy(&result.output);
        for expected in ["B.life = 18;", "stack.objects = [];"] {
            assert!(facts.contains(expected), "missing {expected}: {facts}");
        }
        assert!(
            facts.contains(&format!("{leaver}.participation = conceded;")),
            "{facts}"
        );
    }
}

#[test]
fn multiplayer_fixture_order_does_not_depend_on_the_first_actor() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/01-life/multiplayer-concession-cleanup.mtg"
    ));
    let source = source
        .replace(
            "player C { life = 20; }",
            "player C { life = 20; } player D { life = 20; }",
        )
        .replace("holder = A;", "holder = B;")
        .replace("A pass priority;", "B pass priority;")
        .replace("B concede;", "C concede;");
    let parsed = parse_input(&source, "four-player-departure.mtg").unwrap();
    let pack = crate::compile_fixture_pack(&parsed).unwrap();
    let elaborated = crate::elaborate_input(parsed, &pack).unwrap();
    assert_eq!(
        crate::elaborate_input(elaborated.clone(), &pack).unwrap(),
        elaborated
    );
    let fixture = crate::build_fixture(&elaborated, pack).unwrap();
    let record = fixture.engine.serialization_record();
    let ring = &record.state.active_instance().player_ring;
    assert_eq!(
        ring,
        &vec![
            fixture.players["A"],
            fixture.players["B"],
            fixture.players["C"],
            fixture.players["D"]
        ]
    );
    let result = crate::adapter::execute_source(source.as_bytes(), "four-player-departure.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
    assert!(String::from_utf8_lossy(&result.output).contains("priority.holder = D;"));
}

#[test]
fn nonterminal_concession_cancels_the_departing_players_cast() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/01-life/concede-during-target-choice.mtg"
    ))
    .replace("state {", "state { player C { life = 20; }")
    .replace("B concede;", "checkpoint; A concede; checkpoint;");
    let result = crate::adapter::execute_source(source.as_bytes(), "departing-caster.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
    let facts = String::from_utf8_lossy(&result.output);
    for expected in [
        "result.ended = false;",
        "A.participation = conceded;",
        "stack.objects = [];",
        "B.life = 20;",
        "C.life = 20;",
        "A.hand.objects = [];",
    ] {
        assert!(facts.contains(expected), "missing {expected}: {facts}");
    }
}

#[test]
fn nonterminal_concession_preserves_or_removes_a_pending_trigger_target() {
    let mut execute = crate::adapter::fixture_session();
    let template = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/ARN/oubliette.mtg"
    ))
    .split_once("actions {")
    .unwrap()
    .0;
    for (leaver, with_survivor) in [("B", false), ("B", true), ("A", true)] {
        let survivor = if with_survivor {
            "card \"Devoted Hero\" as $survivor { owner = C; controller = C; zone = battlefield; }"
        } else {
            ""
        };
        let setup = template.replace(
            "state {",
            &format!("state {{ player C {{ life = 20; }} {survivor}"),
        );
        let finish = if leaver == "B" && with_survivor {
            "A choose for $oubliette choice 0 = $survivor;
             checkpoint; A pass priority; C pass priority;"
        } else {
            ""
        };
        let source = format!(
            "{setup} actions {{
            A cast \"Oubliette\" as $oubliette;
            checkpoint; {leaver} concede; checkpoint; {finish}
        }}"
        );
        let result = execute(source.as_bytes(), "departing-trigger.mtg");
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let facts = String::from_utf8_lossy(&result.output);
        for expected in ["result.ended = false;", "stack.objects = [];"] {
            assert!(facts.contains(expected), "missing {expected}: {facts}");
        }
        if leaver == "B" && with_survivor {
            assert!(facts.contains("$survivor.phased_out = true;"), "{facts}");
        }
    }
}

#[test]
fn concession_finishes_resolution_payment_across_binary_checkpoints() {
    let mut execute = crate::adapter::fixture_session();
    for template in [
        include_str!("../../../compliance/cases/sets/2ED/paralyze.mtg"),
        include_str!("../../../compliance/cases/sets/2ED/power-leak.mtg"),
    ] {
        let (setup, original_actions) = template.split_once("actions {").unwrap();
        let first_actions = original_actions.split("A pass priority;").next().unwrap();
        let setup = setup.replace("state {", "state { player C { life = 20; }");
        let source = format!(
            "{setup} actions {{ {first_actions}
            A pass priority; B pass priority; C pass priority;
            A pass priority; B pass priority; C pass priority;
            B pass priority; C pass priority; A pass priority;
            checkpoint; B concede; checkpoint;
        }}"
        );
        let result = execute(source.as_bytes(), "concede-payment.mtg");
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let facts = String::from_utf8_lossy(&result.output);
        for expected in [
            "result.ended = false;",
            "B.participation = conceded;",
            "A.life = 20;",
            "C.life = 20;",
            "stack.objects = [];",
            "$aura.zone = A.graveyard;",
        ] {
            assert!(facts.contains(expected), "missing {expected}: {facts}");
        }
    }
}

#[test]
fn concession_preserves_payment_preparation_across_binary_checkpoints() {
    let mut execute = crate::adapter::fixture_session();
    let cancel_payment =
        include_str!("../../../compliance/cases/sets/2ED/power-leak-cancel-payment.mtg");
    let result = execute(cancel_payment.as_bytes(), "power-leak-cancel-payment.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
    let template = include_str!(
        "../../../compliance/cases/foundation/05-effects/resolution-life-payment-uses-target-owner.mtg"
    );
    for (leaver, answer, life, ownership) in [
        ("B", "", 20, "$tablet.zone = exile;"),
        ("A", "B payment auto;", 10, "$target.owner = B;"),
        ("A", "B payment cancel;", 20, "$target.owner = A;"),
    ] {
        let source = template
            .replace("state {", "state { player C { life = 20; }")
            .replace(
                "B payment auto;",
                &format!("checkpoint; {leaver} concede; checkpoint; {answer} checkpoint;"),
            );
        let result = execute(source.as_bytes(), "concede-prepared-payment.mtg");
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let facts = String::from_utf8_lossy(&result.output);
        for expected in [
            "result.ended = false;".to_owned(),
            format!("{leaver}.participation = conceded;"),
            format!("B.life = {life};"),
            "stack.objects = [];".to_owned(),
            ownership.to_owned(),
        ] {
            assert!(facts.contains(&expected), "missing {expected}: {facts}");
        }
    }
}

#[test]
fn concession_replaces_number_choosers_across_binary_checkpoints() {
    let mut execute = crate::adapter::fixture_session();
    let template = include_str!(
        "../../../compliance/cases/foundation/01-life/replace-departed-number-chooser.mtg"
    );
    for decline in [false, true] {
        let answer = if decline {
            "A cancel decision;"
        } else {
            "A variables x = 5;"
        };
        let source = template.replace("A variables x = 5;", &format!("{answer} checkpoint;"));
        let result = execute(source.as_bytes(), "replace-number.mtg");
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let facts = String::from_utf8_lossy(&result.output);
        for expected in [
            "B.participation = conceded;",
            "D.participation = conceded;",
            "$shape.zone = exile;",
            "battlefield.objects = [];",
            "stack.objects = [];",
            "result.ended = false;",
        ] {
            assert!(facts.contains(expected), "missing {expected}: {facts}");
        }
    }
}

#[test]
fn concession_preserves_number_choices_across_binary_checkpoints() {
    let mut execute = crate::adapter::fixture_session();
    for (template, source_leaves) in [
        (
            include_str!(
                "../../../compliance/cases/foundation/01-life/concession-during-number-choice.mtg"
            ),
            false,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/01-life/number-choice-after-source-owner-leaves.mtg"
            ),
            true,
        ),
    ] {
        for decline in [false, true] {
            let answer = if decline {
                "B cancel decision;"
            } else {
                "B variables x = 5;"
            };
            let source = template.replace("B variables x = 5;", &format!("{answer} checkpoint;"));
            let result = execute(source.as_bytes(), "concede-number.mtg");
            assert_eq!(
                result.code,
                0,
                "{}",
                String::from_utf8_lossy(&result.output)
            );
            let facts = String::from_utf8_lossy(&result.output);
            for expected in [
                "C.participation = conceded;",
                "result.ended = false;",
                "stack.objects = [];",
            ] {
                assert!(facts.contains(expected), "missing {expected}: {facts}");
            }
            if source_leaves {
                assert!(facts.contains("battlefield.objects = [];"), "{facts}");
            } else {
                let (power, toughness) = if decline { (0, 7) } else { (5, 2) };
                for expected in [
                    format!("$shape.power = {power};"),
                    format!("$shape.toughness = {toughness};"),
                ] {
                    assert!(facts.contains(&expected), "missing {expected}: {facts}");
                }
            }
        }
    }
}

#[test]
fn concession_finishes_a_retired_resolution_across_binary_checkpoints() {
    let mut execute = crate::adapter::fixture_session();
    for name in ["Demonic Hordes", "Cyclone"] {
        let source = format!(
            r#"
compliance = 3;
id = "foundation.concession.retired_resolution";
case = "A departing payer does not resume a retired source's resolution";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
state {{
  player C {{ life = 20; }}
  turn {{ number = 2; active = A; phase = ending; step = end; upcoming = [B, A, C]; }}
  priority {{ holder = A; started_with = A; passed = []; }}
  card "{name}" as $source {{ owner = B; controller = B; zone = battlefield; }}
  card "Swamp" as $swamp {{ owner = B; controller = B; zone = battlefield; }}
  card "Island" as $island {{ owner = B; controller = B; zone = battlefield; }}
  card "Mountain" as $draw_card {{ owner = B; zone = library; }}
}}
actions {{
  A pass priority; B pass priority; C pass priority;
  B pass priority; C pass priority; A pass priority;
  checkpoint; B concede; checkpoint;
}}
"#
        );
        let result = execute(source.as_bytes(), "concede-retired-resolution.mtg");
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let facts = String::from_utf8_lossy(&result.output);
        for expected in [
            "result.ended = false;",
            "B.participation = conceded;",
            "A.life = 20;",
            "C.life = 20;",
            "stack.objects = [];",
        ] {
            assert!(facts.contains(expected), "missing {expected}: {facts}");
        }
    }
}

#[test]
fn concession_reassigns_a_resolution_choice_across_binary_checkpoints() {
    let mut execute = crate::adapter::fixture_session();
    let template = include_str!(
        "../../../compliance/cases/sets/2ED/demonic-hordes-upkeep-opponent-chooses-land.mtg"
    );
    let (setup, _) = template.split_once("actions {").unwrap();
    let setup = setup
        .replace(
            "state {",
            "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }",
        )
        .replace(
            "  card \"Grizzly Bears\" as $advance {\n    owner = A; controller = A; zone = battlefield;\n    controlled_since = before_current_turn;\n  }\n",
            "",
        )
        .replace("  card \"Mountain\" as $draw_card { owner = B; zone = library; }\n", "");
    for fourth_player in [false, true] {
        for opponent_chosen in [false, true] {
            let setup = setup.replace(
                "state {",
                if fourth_player {
                    "state { player C { life = 20; } player D { life = 20; }"
                } else {
                    "state { player C { life = 20; }"
                },
            );
            let setup = setup.replace(
                "upcoming = [B, A]",
                if fourth_player {
                    "upcoming = [B, C, D, A]"
                } else {
                    "upcoming = [B, C, A]"
                },
            );
            let fourth_pass = if fourth_player {
                "D pass priority;"
            } else {
                ""
            };
            let selected = if opponent_chosen {
                "B choose for $hordes choice 0 = A;"
            } else {
                ""
            };
            let replacement = if fourth_player {
                "B choose for $hordes choice 0 = C; checkpoint;"
            } else {
                ""
            };
            let source = format!(
                "{setup} actions {{
                A pass priority; B pass priority; C pass priority; {fourth_pass}
                B pass priority; C pass priority; {fourth_pass} A pass priority;
                B payment cancel; {selected}
                checkpoint; A concede; checkpoint;
                {replacement} C choose for $hordes choice 0 = $swamp; checkpoint;
            }}"
            );
            let result = execute(source.as_bytes(), "concede-chooser.mtg");
            assert_eq!(
                result.code,
                0,
                "{}",
                String::from_utf8_lossy(&result.output)
            );
            let facts = String::from_utf8_lossy(&result.output);
            for expected in [
                "result.ended = false;",
                "A.participation = conceded;",
                "stack.objects = [];",
                "$swamp.zone = B.graveyard;",
                "$hordes.tapped = true;",
            ] {
                assert!(facts.contains(expected), "missing {expected}: {facts}");
            }
        }
    }
}

#[test]
fn primitive_game_control_parses_and_round_trips_without_operands() {
    use prost::Message;
    let parsed = parse_input(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/spec/vectors/valid/game-control.mtg"
        )),
        "game-control.mtg",
    )
    .unwrap()
    .actions;
    assert!(matches!(
        parsed[0].kind,
        Some(proto::action::Kind::Mulligan(_))
    ));
    assert!(matches!(
        parsed[1].kind,
        Some(proto::action::Kind::Concede(_))
    ));
    for action in parsed {
        assert_eq!(
            proto::Action::decode(action.encode_to_vec().as_slice()).unwrap(),
            action
        );
    }
    for action in ["A mulligan 1;", "A concede B;", "A mulligan opening_hand;"] {
        let header = BOLT.split_once("actions {").unwrap().0;
        assert!(parse_input(&format!("{header}actions {{ {action} }}"), "extra.mtg").is_err());
    }
}

#[test]
fn mulligan_adapter_tracks_successive_bottom_choices_and_keeps() {
    crate::opening_battlefield_tests::generic_opening_placement_and_decline_execute_through_fixture_adapter();
    crate::opening_battlefield_tests::leyline_axe_pregame_equipment_combat_executes_through_fixture_adapter();
    let (mut engine, mut driver) = opening();
    let actions = actions(
        "A mulligan; B mulligan;
         checkpoint;
         A choose for $opening choice 0 = ordered [1];
         B choose for $opening choice 0 = ordered [1];
         A keep opening_hand; B keep opening_hand;",
    );
    for (index, action) in actions.iter().enumerate() {
        let next = actions
            .get(index + 1)
            .and_then(|action| action.kind.as_ref());
        let status = driver.execute(&mut engine, action, next).unwrap();
        // The answer of A leaves the question to B open.
        if index == 3 {
            assert!(matches!(status, ActionStatus::Suspended));
        } else {
            assert!(matches!(status, ActionStatus::Committed));
        }
        if index == 1 {
            assert_eq!(
                engine.pending_object_group_decision().unwrap().player,
                PlayerId(1)
            );
        }
        if index == 3 {
            assert_eq!(
                engine.pending_object_group_decision().unwrap().player,
                PlayerId(2)
            );
        }
    }
    assert!(engine.pending_object_group_decision().is_none());
    let view = engine.project(PlayerId(1));
    assert!(view.priority.holder.is_some());
    let record = engine.serialization_record();
    assert_eq!(
        MagicEngine::production_replay(record.initial_state, &record.batches).unwrap(),
        *engine.state()
    );
}

#[test]
fn concession_clears_cached_choices_without_resetting_command_identity() {
    for loser in ["A", "B"] {
        let (mut engine, mut driver) = opening();
        for action in actions("A mulligan; B mulligan; checkpoint;") {
            assert!(matches!(
                driver.execute(&mut engine, &action, None).unwrap(),
                ActionStatus::Committed
            ));
        }
        let pending = engine.pending_object_group_decision();
        assert!(pending.is_some());
        let keep = actions("A keep opening_hand;").remove(0);
        assert!(matches!(
            driver.execute(&mut engine, &keep, None).unwrap(),
            ActionStatus::Rejected(_)
        ));
        assert_eq!(engine.pending_object_group_decision(), pending);
        driver.settle_after_payment = true;
        driver.settle_after_target_choice = true;
        let next = driver.next_command;
        let player_ids = driver.players.clone();
        let command = actions(&format!("{loser} concede;")).remove(0);
        assert!(matches!(
            driver.execute(&mut engine, &command, None).unwrap(),
            ActionStatus::Committed
        ));
        assert_eq!(driver.next_command, next + 1);
        assert_eq!(driver.players, player_ids);
        assert!(!driver.settle_after_payment);
        assert!(!driver.settle_after_target_choice);
        assert!(engine.pending_object_group_decision().is_none());
        assert!(matches!(
            engine.state().status(),
            vizier_magic::state::MatchStatus::Ended { .. }
        ));
    }
}
