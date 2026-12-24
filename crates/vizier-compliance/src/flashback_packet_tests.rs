//! Recipient impact: existing `compiler_flashback`, `compiler_library_search_basic_land`,
//! `compiler_continuous_effect` and MTG `flashback`/`zone_move` owners compose supported
//! costs, target moves, search choices and temporary effects. No new wire shape.
//! Positive cases: `set.ODY.morgue-theft`, `set.ISD.silent-departure`,
//! `set.ODY.deep-reconnaissance`, `set.ODY.reckless-charge`, `set.DKA.wild-hunger`,
//! `set.ODY.sylvan-might`, and `foundation.effects.search_basic_land_to_battlefield_tapped`.
//! Negative cases: `set.DKA.artful-dodge`, `set.JUD.defy-gravity`,
//! `foundation.casting.flashback_near_miss`, and
//! `foundation.effects.move_target_from_graveyard_rejects_battlefield`.
//! Additional proof: normal-cast prefixes, invalid graveyard targets, search near misses,
//! underpayment, exile recasts and fizzling targets below. Local `PlayerView` tests
//! cover both recipients at initialization, payment, search and resolution;
//! unified integration admission remains unverified until its source-bound report.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CASES: [&str; 8] = [
    include_str!("testdata/morgue-theft-probe.mtg"),
    include_str!("testdata/silent-departure-probe.mtg"),
    include_str!("testdata/deep-reconnaissance-probe.mtg"),
    include_str!("testdata/artful-dodge-probe.mtg"),
    include_str!("testdata/defy-gravity-probe.mtg"),
    include_str!("testdata/reckless-charge-probe.mtg"),
    include_str!("testdata/wild-hunger-probe.mtg"),
    include_str!("testdata/sylvan-might-probe.mtg"),
];

fn compiler() -> CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER
        .get_or_init(|| {
            CasePackCompiler::for_named_cards(&[
                "Morgue Theft",
                "Urza's Bauble",
                "Silent Departure",
                "Deep Reconnaissance",
                "Artful Dodge",
                "Defy Gravity",
                "Reckless Charge",
                "Wild Hunger",
                "Sylvan Might",
                "Murder",
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
            ])
            .unwrap()
        })
        .clone()
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, category: CaseCategory) -> ExecutedFixture {
    let parsed = parse_input(source, "flashback-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(executed.report.category, category, "{:?}", executed.report);
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let committed = if category == CaseCategory::Illegal {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        input.actions.len() - 1
    } else {
        assert!(executed.report.replay_checked);
        input.actions.len()
    };
    assert!(
        executed.report.outcomes[..committed].iter().all(|outcome| {
            matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )
        }),
        "{:?}",
        executed.report
    );
    executed
}

fn facts(source: &str, category: CaseCategory) -> String {
    let executed = run(source, category);
    let parsed = parse_input(source, "flashback-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn prefix(source: &str) -> String {
    format!(
        "{}}}\n",
        source.split_once("  A cast $flashback as $cast").unwrap().0
    )
}

fn has_keyword(executed: &ExecutedFixture, keyword: &str) -> bool {
    let engine = &executed.fixture.engine;
    let keyword = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(keyword)
        .unwrap();
    let target = crate::observe::live_aliases(engine, &executed.lineages)["target"];
    engine
        .current_characteristics(target)
        .unwrap()
        .keywords
        .contains(&keyword)
}

pub(crate) fn normal_casts_resolve_to_graveyard_before_flashback() {
    for source in CASES {
        let output = facts(&prefix(source), CaseCategory::Legal);
        assert!(
            output.contains("$flashback.zone = A.graveyard;"),
            "{output}"
        );
    }
    for (source, keyword) in [
        (CASES[4], "Flying"),
        (CASES[5], "Haste"),
        (CASES[6], "Trample"),
        (CASES[7], "Trample"),
    ] {
        assert!(has_keyword(
            &run(&prefix(source), CaseCategory::Legal),
            keyword
        ));
    }
}

pub(crate) fn evasion_rejects_only_the_block_and_flashback_exiles() {
    for source in [CASES[3], CASES[4]] {
        let output = facts(source, CaseCategory::Illegal);
        assert!(output.contains("$flashback.zone = exile;"), "{output}");
        let no_spell = actions(
            source,
            "A attack [$target] at B hold; B block [$blocker -> $target];",
        );
        run(&no_spell, CaseCategory::Legal);
    }
    assert!(has_keyword(&run(CASES[4], CaseCategory::Illegal), "Flying"));
}

pub(crate) fn creature_targets_and_graveyard_ownership_are_enforced() {
    for (index, source) in CASES
        .into_iter()
        .enumerate()
        .filter(|(index, _)| *index != 2)
    {
        let source = actions(source, "A cast $flashback targeting A;");
        let output = facts(&source, CaseCategory::Illegal);
        assert!(
            output.contains("$flashback.zone = A.hand;"),
            "{index}: {output}"
        );
    }
    for replacement in [
        "owner = B; controller = B; zone = graveyard;",
        "owner = A; controller = A; zone = battlefield;",
    ] {
        let source = CASES[0].replace(
            "as $target { owner = A; controller = A; zone = graveyard; }",
            &format!("as $target {{ {replacement} }}"),
        );
        run(
            &actions(&source, "A cast $flashback targeting $target;"),
            CaseCategory::Illegal,
        );
    }
    let target = "card @creature as $target";
    assert!(CASES[0].contains(target));
    let source = CASES[0].replace(target, "card \"Urza's Bauble\" as $target");
    run(
        &actions(&source, "A cast $flashback targeting $target;"),
        CaseCategory::Illegal,
    );
    // An unrestricted creature target includes creatures controlled by opponents.
    for source in [CASES[1], CASES[3], CASES[4], CASES[5], CASES[6], CASES[7]] {
        let source = source
            .replace(
                "as $target { owner = A; controller = A;",
                "as $target { owner = B; controller = B;",
            )
            .replace(
                "as $target { owner = B; controller = A;",
                "as $target { owner = B; controller = B;",
            );
        run(
            &actions(&source, "A cast $flashback targeting $target;"),
            CaseCategory::Legal,
        );
    }
}

pub(crate) fn flashback_requires_full_alternative_cost_and_cannot_recast_exile() {
    let costs = [
        "colorless: 4, black: 0",
        "colorless: 3, blue: 1",
        "colorless: 3, green: 1",
        "blue: 0",
        "blue: 0",
        "colorless: 1, red: 1",
        "colorless: 2, red: 1",
        "colorless: 3, green: 1",
    ];
    for (index, source) in CASES.into_iter().enumerate() {
        let source = source.replace(
            "controller = A; zone = hand; }",
            "controller = A; zone = graveyard; }",
        );
        let start = source.find("  mana A = ").unwrap();
        let end = start + source[start..].find(';').unwrap() + 1;
        let mut source = source;
        source.replace_range(start..end, &format!("  mana A = {{ {} }};", costs[index]));
        let cast = if index == 2 {
            "A cast $flashback;"
        } else {
            "A cast $flashback targeting $target;"
        };
        run(&actions(&source, cast), CaseCategory::Illegal);
    }
    let source = actions(
        CASES[5],
        "A cast $flashback targeting $target; checkpoint; A cast $flashback targeting $target; A cast $flashback targeting $target;",
    );
    let output = facts(&source, CaseCategory::Illegal);
    assert!(output.contains("$flashback.zone = exile;"));
}

pub(crate) fn temporary_keywords_and_both_stats_expire_at_cleanup() {
    for (source, keyword) in [
        (CASES[3], None),
        (CASES[4], Some("Flying")),
        (CASES[5], Some("Haste")),
        (CASES[6], Some("Trample")),
        (CASES[7], Some("Trample")),
    ] {
        let source = source.replace("state {", "state {\n  turn { number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }\n  card \"Island\" as $draw { owner = B; zone = library; }");
        let source = actions(
            &source,
            "A cast $flashback targeting $target; checkpoint; A cast $flashback targeting $target; A pass priority; B pass priority; A pass priority; B pass priority;",
        );
        let executed = run(&source, CaseCategory::Legal);
        if let Some(keyword) = keyword {
            assert!(!has_keyword(&executed, keyword));
        }
        let engine = &executed.fixture.engine;
        assert_eq!(engine.state().active_effects().count(), 0);
        let target = crate::observe::live_aliases(engine, &executed.lineages)["target"];
        let characteristics = engine.current_characteristics(target).unwrap();
        assert_eq!(characteristics.power.unwrap().get(), 2);
        assert_eq!(characteristics.toughness.unwrap().get(), 2);
        assert!(facts(&source, CaseCategory::Legal).contains("turn.number = 3;"));
    }
}

pub(crate) fn search_can_fail_to_find_and_rejects_nonbasic_or_opposing_land() {
    let source = CASES[2].to_owned();
    let declined = actions(
        &source,
        "A cast $flashback; A choose for $flashback choice 0 = []; checkpoint; A cast $flashback; A choose for $flashback choice 0 = [];",
    );
    let output = facts(&declined, CaseCategory::Legal);
    assert!(output.contains("$land.zone = A.library;"));
    assert!(output.contains("$flashback.zone = exile;"));
    assert!(output.contains("A.library.identity_epoch = 2;"), "{output}");
    let nonbasic = source.replace("state {", "definitions { card @nonbasic { name = \"Generic Nonbasic\"; types = [land]; } }\nstate {").replace("card \"Forest\" as $land", "card @nonbasic as $land");
    for source in [
        nonbasic,
        source.replace(
            "card \"Forest\" as $land { owner = A;",
            "card \"Forest\" as $land { owner = B;",
        ),
    ] {
        let invalid = actions(
            &source,
            "A cast $flashback; A choose for $flashback choice 0 = [$land];",
        );
        let parsed = parse_input(&invalid, "search-near-miss.mtg").unwrap();
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
        assert_eq!(result.report.category, CaseCategory::Illegal);
        assert_eq!(
            result.report.diagnostic.as_deref(),
            Some("object-group answer is outside the pending choice")
        );
        let valid = actions(
            &source,
            "A cast $flashback; A choose for $flashback choice 0 = [$first];",
        );
        let output = facts(&valid, CaseCategory::Legal);
        assert!(output.contains("$first.zone = battlefield;"));
        assert!(output.contains("$first.tapped = true;"));
        assert!(output.contains("A.library.identity_epoch = 1;"));
    }
}

pub(crate) fn departing_flashback_targets_still_exile_the_spell() {
    for (index, source) in CASES
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !matches!(index, 0 | 2))
    {
        let source = source.replace("state {", "state { mana B = { black: 2, colorless: 1 };");
        let source = source.replace(
            "controller = A; zone = hand; }",
            "controller = A; zone = graveyard; }",
        );
        let source = actions(
            &source,
            "A cast $flashback targeting $target hold; A pass priority; B cast \"Murder\" as $destroy targeting $target;",
        );
        let output = facts(&source, CaseCategory::Legal);
        let graveyard = if index == 1 { "B" } else { "A" };
        assert!(
            output.contains(&format!("$target.zone = {graveyard}.graveyard;")),
            "{output}"
        );
        assert!(output.contains("$flashback.zone = exile;"), "{output}");
    }
}

pub(crate) fn assigned_cases_agree_through_player_view() {
    let sources = CASES
        .iter()
        .map(|source| source.as_bytes())
        .collect::<Vec<_>>();
    let mut session = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (index, source) in CASES.into_iter().enumerate() {
        let expected = u8::from(matches!(index, 3 | 4));
        let native = session(
            source.as_bytes(),
            "flashback-packet.mtg",
            ExecutionPath::Native,
        );
        let recipient = session(
            source.as_bytes(),
            "flashback-packet.mtg",
            ExecutionPath::PlayerView,
        );
        assert_eq!(
            native.code,
            expected,
            "{}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            expected,
            "{}",
            String::from_utf8_lossy(&recipient.output)
        );
        if expected == 0 {
            assert_eq!(recipient.output, native.output);
        }
    }
}
