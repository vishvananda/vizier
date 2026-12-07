use super::{ExecutionPath, compare, execute_source_with_path};

pub(super) fn dash_casts_agree_through_player_view() {
    crate::dash_modular_packet_tests::pitiless_horde();
    crate::dash_modular_packet_tests::sprinting_warbrute();
    crate::dash_modular_packet_tests::lightning_berserker();
    crate::dash_modular_packet_tests::reckless_imp();
    crate::dash_modular_packet_tests::riders_of_rohan();
    crate::dash_modular_packet_tests::warbrute_requires_attack_only_when_able();
    crate::dash_modular_packet_tests::imp_flying_and_cannot_block_are_independent();
    crate::dash_modular_packet_tests::pitiless_dash_requires_two_black();
    crate::dash_modular_packet_tests::warbrute_dash_requires_four_mana();
    crate::dash_modular_packet_tests::champion_dash_requires_four_mana();
    crate::dash_modular_packet_tests::riders_dash_requires_six_mana();
    crate::dash_modular_packet_tests::lightning_dash_requires_red();
    crate::dash_modular_packet_tests::imp_dash_requires_two_mana();
    crate::dash_modular_packet_tests::lightning_pump_requires_red_and_each_activation_pays();

    for slug in [
        "exiled-cast",
        "owner-hand",
        "opponent-end-step",
        "colored-cost",
        "haste",
        "normal-cast-near-miss",
        "reentered-near-miss",
    ] {
        compare(&format!(
            "compliance/cases/foundation/02-casting/dash-{slug}.mtg"
        ));
    }
    for case in [
        "FRF/alesha-s-vanguard",
        "FRF/mardu-scout",
        "DTK/kolaghan-skirmisher",
        "DTK/screamreach-brawler",
    ] {
        compare(&format!("compliance/cases/sets/{case}.mtg"));
    }
    for slug in ["normal-no-haste", "underpayment", "reject-timing"] {
        let relative = format!("compliance/cases/foundation/02-casting/dash-{slug}.mtg");
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let source = std::fs::read(root.join(&relative)).unwrap();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_source_with_path(&source, &relative, path);
            assert_eq!(
                result.code,
                1,
                "{relative}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
    }
}

#[test]
fn concurrent_dash_returns_do_not_follow_a_recast_incarnation() {
    let source = r#"
compliance = 3;
id = "test.dash_concurrent_recast";
case = "Concurrent Dash returns bind their exact incarnations";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
state {
  turn { number = 2; active = B; phase = postcombat_main; step = none; upcoming = [A, B]; }
  priority { holder = A; started_with = A; passed = []; }
  card "Generic Concurrent Dash Subject" as $first { owner = A; controller = A; zone = hand; }
  card "Generic Concurrent Dash Subject" as $second { owner = B; controller = B; zone = hand; }
}
actions {
  A cast $first choosing { mode_group 1 = [mode 2]; };
  B cast $second choosing { mode_group 1 = [mode 2]; };
  B pass priority;
  A activate $first ability printed 3;
  B pass priority;
  A cast $first choosing { mode_group 1 = [mode 1]; };
  B pass priority;
  A pass priority;
  B pass priority;
  A pass priority;
  B pass priority;
  A pass priority;
  B pass priority;
  A pass priority;
}
"#;
    let mut outputs = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let parsed = crate::parse_input(source, "dash-concurrent-recast.mtg").unwrap();
        let card = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-000000007109","name":"Generic Concurrent Dash Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Flash\nDash {0}\n{0}: Return this creature to its owner's hand.","power":"3","toughness":"3","keywords":["Flash","Dash"]}"#).unwrap();
        let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
            &["Generic Concurrent Dash Subject"],
            &[card],
        )
        .unwrap();
        let pack = compiler
            .compile_with_candidate_names(
                &parsed.definitions,
                &parsed.overlay_hash,
                &["Generic Concurrent Dash Subject".to_owned()],
            )
            .unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let executed = crate::execute_fixture_with_path(
            crate::build_fixture(&input, pack).unwrap(),
            &input,
            path,
        )
        .unwrap();
        assert_eq!(
            executed.report.category,
            crate::CaseCategory::Legal,
            "{path:?}: {:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);
        let output =
            crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
        for fact in [
            "$first.zone = battlefield;",
            "$second.zone = B.hand;",
            "stack.objects = [];",
        ] {
            assert!(
                output.lines().any(|line| line == fact),
                "{path:?}: {output}"
            );
        }
        outputs.push(output);
    }
    assert_eq!(outputs[0], outputs[1]);
}

#[test]
fn hypothetical_dash_costs_return_to_the_owners_hand() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "dash-zero-cost",
            include_bytes!("testdata/dash-zero-cost.mtg"),
            include_str!("testdata/dash-zero-cost.check"),
        ),
        (
            "dash-generic-cost",
            include_bytes!("testdata/dash-generic-cost.mtg"),
            include_str!("testdata/dash-generic-cost.check"),
        ),
        (
            "dash-hybrid-cost",
            include_bytes!("testdata/dash-hybrid-cost.mtg"),
            include_str!("testdata/dash-hybrid-cost.check"),
        ),
    ]);
}
