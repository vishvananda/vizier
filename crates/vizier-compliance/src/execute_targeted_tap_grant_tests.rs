use super::*;
use vizier_magic::CardPack;

macro_rules! card_case {
    ($path:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/sets/",
            $path,
            ".mtg"
        ))
    };
}

fn verify_actions(source: &str, pack: &CardPack, rejected: bool) -> crate::ExecutedFixture {
    let parsed = parse_input(source, "targeted-tap-grant.mtg").unwrap();
    let input = elaborate_input(parsed, pack).unwrap();
    let fixture = build_fixture(&input, pack.clone()).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    assert_eq!(
        result.report.category,
        if rejected {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        },
        "{:?}",
        result.report
    );
    assert!(
        result.report.outcomes[..input.actions.len() - 1]
            .iter()
            .all(|outcome| outcome.result() == proto::ActionResult::Committed)
    );
    assert_eq!(
        result.report.outcomes.last().unwrap().result(),
        if rejected {
            proto::ActionResult::Rejected
        } else {
            proto::ActionResult::Committed
        }
    );
    if !rejected {
        assert!(result.report.replay_checked);
    }
    result
}

fn assert_tapped(result: &crate::ExecutedFixture, alias: &str, tapped: bool) {
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let ObjectRole::Permanent(permanent) =
        &engine.state().objects().get(aliases[alias]).unwrap().role
    else {
        panic!("{alias} must remain a permanent");
    };
    assert_eq!(permanent.tapped, tapped, "{alias}");
}

fn verify_tap_bound(source: &str, source_alias: &str, high_alias: &str, pack: &CardPack) {
    // Illegal portable expectations omit intermediate observations. Prove the
    // first activation resolved, and that only the second action was rejected.
    let result = verify_actions(source, pack, true);
    for (alias, tapped) in [
        (source_alias, true),
        ("valid", true),
        ("second", false),
        (high_alias, false),
    ] {
        assert_tapped(&result, alias, tapped);
    }
    // An already tapped creature is legal: no implicit "untapped" restriction.
    verify_actions(
        &source.replace(&format!("targeting ${high_alias}"), "targeting $valid"),
        pack,
        false,
    );
    let first_only = source.replace(
        &format!("  A activate $second ability printed 1 targeting ${high_alias};\n"),
        "",
    );
    let repeated = format!(
        "{}  A activate ${source_alias} ability printed 1 targeting $valid;\n}}\n",
        first_only.trim_end().strip_suffix('}').unwrap()
    );
    verify_actions(&repeated, pack, true);
    // Cast the catalog source to establish genuine summoning sickness instead
    // of guessing a control-history timestamp in the authored fixture.
    let old_state = format!(
        "as ${source_alias} {{\n    owner = A; controller = A; zone = battlefield;\n    controlled_since = before_current_turn;\n  }}"
    );
    let fresh = first_only
        .replace(
            &old_state,
            &format!("as ${source_alias} {{ owner = A; zone = hand; }}"),
        )
        .replace(
            "actions {",
            &format!("actions {{\n  A cast ${source_alias};"),
        );
    assert_ne!(fresh, first_only);
    verify_actions(&fresh, pack, true);
}

pub(super) fn bounded_tap_cases_reject_only_the_illegal_activation() {
    let compiler = crate::CasePackCompiler::new().unwrap();
    for (source, source_alias, high_alias) in [
        (card_case!("THS/ephara-s-warden"), "warden", "too_powerful"),
        (
            card_case!("ROE/kor-line-slinger"),
            "slinger",
            "too_powerful",
        ),
        (
            card_case!("TSP/errant-doomsayers"),
            "doomsayers",
            "too_tough",
        ),
    ] {
        let parsed = parse_input(source, "bounded-tap.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        verify_tap_bound(source, source_alias, high_alias, &pack);
    }
}

fn verify_haste_duration(source: &str, active: bool, pack: &CardPack) {
    let haste = pack.catalog().registries.keywords.id_for("Haste").unwrap();
    let source = if active {
        source.replace("  B attack [$advance] at A;\n", "")
    } else {
        source.to_owned()
    };
    // Restore the continuous effect before exercising both haste rules.
    let source = source.replace(
        "  A activate $target",
        "  checkpoint;\n  A activate $target",
    );
    let result = verify_actions(&source, pack, false);
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let characteristics = engine.current_characteristics(aliases["target"]).unwrap();
    assert_eq!(characteristics.keywords.contains(&haste), active);
    if !active {
        let view = engine.project(result.fixture.players["B"]);
        assert_eq!(view.turn.active_player, Some(result.fixture.players["B"]));
    }
}

pub(super) fn haste_cases_allow_tap_and_attack_then_expire() {
    let sources = [
        card_case!("KHM/axgard-cavalry"),
        card_case!("SOK/akki-drillmaster"),
        card_case!("M19/goblin-motivator"),
        card_case!("AKH/bloodlust-inciter"),
    ];
    let definitions = parse_input(sources[0], "temporary-haste.mtg")
        .unwrap()
        .definitions;
    let pack = crate::compile_case_pack(&definitions).unwrap();
    for source in sources {
        assert_eq!(
            parse_input(source, "temporary-haste.mtg")
                .unwrap()
                .definitions,
            definitions
        );
        verify_haste_duration(source, true, &pack);
        verify_haste_duration(source, false, &pack);
    }
    let no_grant = format!(
        "{}  A activate $target ability printed 2 targeting B;\n}}\n",
        sources[0].split("  A activate $").next().unwrap()
    );
    verify_actions(&no_grant, &pack, true);
}

pub(super) fn negative_power_grant_leaves_toughness_unchanged_and_expires() {
    let source = card_case!("PLC/saltfield-recluse");
    let parsed = parse_input(source, "negative-power.mtg").unwrap();
    let pack = crate::CasePackCompiler::for_named_cards(&["Forest", "Saltfield Recluse"])
        .unwrap()
        .compile_fixture(&parsed)
        .unwrap();
    let before_cleanup = source.replace("  B attack [] at A;\n", "");
    for (source, power) in [(before_cleanup.as_str(), 1), (source, 3)] {
        let source = source.replace("  A attack", "  checkpoint;\n  A attack");
        let result = verify_actions(&source, &pack, false);
        let characteristics = result
            .fixture
            .engine
            .current_characteristics(result.fixture.objects["target"])
            .unwrap();
        assert_eq!(characteristics.power.unwrap().get(), power);
        assert_eq!(characteristics.toughness.unwrap().get(), 3);
    }
}
