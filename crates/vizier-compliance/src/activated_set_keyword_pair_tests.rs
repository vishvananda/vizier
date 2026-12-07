//! Two parsed temporary set grants share the ordinary duration and capture owners.
#[test]
fn activated_set_keyword_pairs_apply_once_and_expire_at_cleanup() {
    crate::oil_counter_packet_review_tests::oil_cards_match_their_full_canonical_cases();
    crate::oil_counter_packet_review_tests::every_oil_activation_requires_its_counter_and_repeated_activations_spend_it();
    crate::oil_counter_packet_review_tests::tap_costs_require_untapped_ready_sources_and_paid_costs_require_enough_mana();
    crate::oil_counter_packet_review_tests::sac_and_steward_require_sorcery_timing_including_an_empty_stack();
    crate::oil_counter_packet_review_tests::target_domains_and_discard_costs_are_enforced();
    crate::oil_counter_packet_review_tests::oil_and_discard_costs_commit_before_ability_resolution(
    );
    crate::corpus_keyword_spell_packet_tests::keyword_and_count_compositions_agree_through_both_recipients();
    let definitions = r#"
    definitions {
      card @grant { name = "Generic Paired Grant"; types = [planeswalker]; loyalty = 5; oracle_text = "0: Creatures you control gain flying and double strike until end of turn."; }
      card @ally { name = "Generic Paired Ally"; types = [creature]; power = 2; toughness = 2; }
      card @blocker { name = "Generic Paired Blocker"; types = [creature]; power = 1; toughness = 8; }
      card @ground { name = "Generic Ground Sweep"; types = [instant]; oracle_text = "Generic Ground Sweep deals 3 damage to target creature without flying."; }
    }
    "#;
    let ordinary = r"
    state {
      card @grant as $grant { owner = A; controller = A; zone = battlefield; }
      card @grant as $grant2 { owner = A; controller = A; zone = battlefield; }
      card @ally as $ally { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
      card @blocker as $blocker { owner = B; controller = B; zone = battlefield; }
    }
    ";
    let ending = r#"
    state {
      turn { number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }
      priority { holder = A; started_with = A; passed = []; }
      card @grant as $grant { owner = A; controller = A; zone = battlefield; }
      card @ally as $ally { owner = A; controller = A; zone = battlefield; }
      card "Island" as $draw { owner = B; zone = library; }
    }
    "#;
    let cases = [
        (ordinary, "A activate $grant ability printed 1; A activate $grant2 ability printed 1; A attack [$ally] at B;", 0, "B.life = 16;"),
        (ordinary, "A activate $grant ability printed 1; A attack [$ally] at B hold; B block [$blocker -> $ally];", 1, "illegal"),
        (ending, "A activate $grant ability printed 1; A pass priority; B pass priority; A pass priority; B pass priority; B cast @ground as $ground targeting $ally;", 0, "$ally.zone = A.graveyard;"),
    ].map(|(state, actions, code, expected)| (format!(r#"compliance = 3;
      id = "foundation.effects.activated_set_keyword_pair";
      case = "Parsed activated set grants";
      rules = "mcr-2026-08-07"; oracle = "oracle-2026-08-22";
      defaults = isolated_action_v3;
      {definitions} {state} actions {{ {actions} }}"#), code, expected));
    let sources = cases
        .iter()
        .map(|(source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, code, expected) in cases {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source.as_bytes(), "activated-set-keywords", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, code, "{path:?}: {output}");
            assert!(
                output.contains(expected),
                "{path:?}: missing {expected}: {output}"
            );
        }
    }
}

#[test]
fn overload_casting_forms_retain_their_continuous_contributions() {
    crate::corpus_keyword_spell_packet_tests::graveyard_compositions_agree_through_both_recipients(
    );
    crate::corpus_keyword_spell_packet_tests::sacrifice_precedes_resolution_and_subtype_counts_update_on_departure();
    let cases = [
        (
            include_bytes!(
                "../../../compliance/cases/foundation/02-casting/overload-all-controlled.mtg"
            )
            .as_slice(),
            include_str!(
                "../../../compliance/cases/foundation/02-casting/overload-all-controlled.check"
            ),
        ),
        (
            include_bytes!(
                "../../../compliance/cases/foundation/02-casting/overload-normal-single-target.mtg"
            )
            .as_slice(),
            include_str!(
                "../../../compliance/cases/foundation/02-casting/overload-normal-single-target.check"
            ),
        ),
        (
            include_bytes!(
                "../../../compliance/cases/foundation/02-casting/overload-grant-first-strike.mtg"
            )
            .as_slice(),
            include_str!(
                "../../../compliance/cases/foundation/02-casting/overload-grant-first-strike.check"
            ),
        ),
        (
            include_bytes!("../../../compliance/cases/foundation/02-casting/overload-expires.mtg")
                .as_slice(),
            include_str!("../../../compliance/cases/foundation/02-casting/overload-expires.check"),
        ),
    ];
    let sources = cases.iter().map(|(source, _)| *source).collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, check) in cases {
        let check = vizier_compliance_core::template::expand_check(
            check,
            std::str::from_utf8(source).expect("case text"),
            None,
        )
        .expect("bound Overload checks");
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source, "overload-continuous", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{path:?}: {output}");
            for expected in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.contains(expected),
                    "{path:?}: missing {expected}: {output}"
                );
            }
        }
    }
}

#[test]
fn printed_overload_cases_agree_through_both_recipients() {
    assert_overload_cases(&[
        (
            "printed-cheaper-cost-control",
            include_bytes!(
                "../../../compliance/cases/foundation/02-casting/overload-cheaper-cost.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/02-casting/overload-cheaper-cost.check"
            ),
        ),
        (
            "printed-hexproof-targetless",
            include_bytes!(
                "../../../compliance/cases/foundation/02-casting/overload-hexproof-targetless.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/02-casting/overload-hexproof-targetless.check"
            ),
        ),
        (
            "printed-normal-hexproof-control",
            include_bytes!(
                "../../../compliance/cases/foundation/02-casting/overload-normal-hexproof.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/02-casting/overload-normal-hexproof.check"
            ),
        ),
        (
            "printed-instant-timing-control",
            include_bytes!(
                "../../../compliance/cases/foundation/02-casting/overload-sorcery-timing.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/02-casting/overload-sorcery-timing.check"
            ),
        ),
    ]);
}

#[test]
fn original_overload_cost_target_and_timing_edges_remain_paired() {
    assert_overload_cases(&[
        (
            "overload-cheaper-cost-original",
            include_bytes!("testdata/overload-cheaper-cost-original.mtg"),
            include_str!("testdata/overload-cheaper-cost-original.check"),
        ),
        (
            "overload-hexproof-targetless-original",
            include_bytes!("testdata/overload-hexproof-targetless-original.mtg"),
            include_str!("testdata/overload-hexproof-targetless-original.check"),
        ),
        (
            "overload-normal-hexproof-original",
            include_bytes!("testdata/overload-normal-hexproof-original.mtg"),
            include_str!("testdata/overload-normal-hexproof-original.check"),
        ),
        (
            "overload-sorcery-timing-original",
            include_bytes!("testdata/overload-sorcery-timing-original.mtg"),
            include_str!("testdata/overload-sorcery-timing-original.check"),
        ),
    ]);
}

fn assert_overload_cases(cases: &[(&str, &[u8], &str)]) {
    let sources = cases
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in cases {
        let text = std::str::from_utf8(source).expect("case text");
        let check = vizier_compliance_core::template::expand_check(check, text, None)
            .expect("bound Overload checks");
        let expected_code = u8::from(check.lines().any(|line| line.trim() == "illegal;"));
        let native = execute(source, name, crate::ExecutionPath::Native);
        let recipient = execute(source, name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            expected_code,
            "native {name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            expected_code,
            "recipient {name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if expected_code == 0 {
            assert_eq!(native.output, recipient.output, "{name}");
            let observed = String::from_utf8_lossy(&native.output);
            for fact in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    observed.contains(fact),
                    "{name}: missing {fact}: {observed}"
                );
            }
        }
    }
}
