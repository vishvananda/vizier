//! Recipient impact: these eight cards compose existing combat-keyword filters,
//! source pumps, discard/tap payments, counters and limited mana abilities.
//! Owners are `compiler_triggers::combat_relation`, `compiler_activation_limits`,
//! combat trigger capture, source counters and mana activation timing. No new
//! representation or visibility is added. The eight canonical set cases below
//! and their negative derivatives exercise initial views, issued actions,
//! payment, resolution and cleanup through both recipients with replay.
//! Unified integration admission remains unverified by this local packet.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
        )
    };
}
const PUMPERS: [(&str, &str, i64, i64, i64); 5] = [
    (
        (
            include_str!("testdata/sets-SOM-ezuri-s-archers-mutation.mtg"),
            include_str!("testdata/sets-SOM-ezuri-s-archers-mutation.check"),
        )
            .0,
        "archer",
        1,
        2,
        3,
    ),
    (
        (
            include_str!("testdata/sets-SNC-high-rise-sawjack-mutation.mtg"),
            include_str!("testdata/sets-SNC-high-rise-sawjack-mutation.check"),
        )
            .0,
        "sawjack",
        2,
        3,
        2,
    ),
    (
        (
            include_str!("testdata/sets-M15-netcaster-spider-mutation.mtg"),
            include_str!("testdata/sets-M15-netcaster-spider-mutation.check"),
        )
            .0,
        "spider",
        2,
        3,
        2,
    ),
    (
        (
            include_str!("testdata/sets-WAR-snarespinner-mutation.mtg"),
            include_str!("testdata/sets-WAR-snarespinner-mutation.check"),
        )
            .0,
        "spinner",
        1,
        3,
        2,
    ),
    (
        (
            include_str!("testdata/sets-EOE-skystinger-mutation.mtg"),
            include_str!("testdata/sets-EOE-skystinger-mutation.check"),
        )
            .0,
        "skystinger",
        3,
        3,
        5,
    ),
];
const ARCHER: (&str, &str) = case!("ODY/krosan-archer");
const SLOTH: (&str, &str) = case!("J25/hungry-megasloth");
const GUIDE: (&str, &str) = case!("WOE/scarecrow-guide");
const KEYWORD_PUMP: &str = include_str!(
    "../../../compliance/cases/foundation/03-combat/source-blocks-keyword-pump-expires.mtg"
);
const LIMITED_MANA: &str = include_str!("testdata/paid-color-choice-repeat-review.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Aegis Turtle",
            "Aven Envoy",
            "Ezuri's Archers",
            "High-Rise Sawjack",
            "Netcaster Spider",
            "Snarespinner",
            "Skystinger",
            "Krosan Archer",
            "Hungry Megasloth",
            "Scarecrow Guide",
            "Kraken Hatchling",
            "Urza's Bauble",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, category: CaseCategory) -> String {
    let parsed = parse_input(source, "reach-activation-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut outputs = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        if let Err(error) = &result
            && path == ExecutionPath::PlayerView
            && category == CaseCategory::Illegal
            && error.kind() == crate::ComplianceErrorKind::RecipientRejected
        {
            // Admission may reject before the rules diagnostic. The identical
            // prefix must still execute and replay through the recipient boundary.
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            let executed = execute_fixture_with_path(
                build_fixture(&prefix, pack.clone()).unwrap(),
                &prefix,
                path,
            )
            .unwrap();
            assert_eq!(executed.report.category, CaseCategory::Legal);
            assert_eq!(executed.report.outcomes.len(), prefix.actions.len());
            assert!(executed.report.replay_checked);
            continue;
        }
        let executed = result.unwrap_or_else(|error| panic!("{path:?}: {error}\n{source}"));
        assert_eq!(
            executed.report.category, category,
            "{path:?}: {:?}\n{source}",
            executed.report
        );
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{path:?}: {:?}\n{source}",
            executed.report
        );
        let committed = input.actions.len() - usize::from(category == CaseCategory::Illegal);
        assert!(
            executed.report.outcomes[..committed]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "{:?}",
            executed.report
        );
        if category == CaseCategory::Illegal {
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
            assert_ne!(executed.report.diagnostic.as_deref(), Some("no_priority"));
        } else {
            assert!(executed.report.replay_checked);
        }
        outputs.push(serialize_observation(&observe(&executed, &input).unwrap()).unwrap());
    }
    if outputs.len() == 2 {
        assert_eq!(
            outputs[0], outputs[1],
            "native and recipient observations differ"
        );
    }
    outputs.remove(0)
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn append(source: &str, body: &str) -> String {
    format!(
        "{}\n{body}\n}}\n",
        source.trim_end().strip_suffix('}').unwrap()
    )
}

fn facts(output: &str, expected: &str) {
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn canonical_cases_match_on_both_boundaries() {
    for (source, check) in [
        (
            include_str!("testdata/sets-SOM-ezuri-s-archers-mutation.mtg"),
            include_str!("testdata/sets-SOM-ezuri-s-archers-mutation.check"),
        ),
        (
            include_str!("testdata/sets-SNC-high-rise-sawjack-mutation.mtg"),
            include_str!("testdata/sets-SNC-high-rise-sawjack-mutation.check"),
        ),
        (
            include_str!("testdata/sets-M15-netcaster-spider-mutation.mtg"),
            include_str!("testdata/sets-M15-netcaster-spider-mutation.check"),
        ),
        (
            include_str!("testdata/sets-WAR-snarespinner-mutation.mtg"),
            include_str!("testdata/sets-WAR-snarespinner-mutation.check"),
        ),
        (
            include_str!("testdata/sets-EOE-skystinger-mutation.mtg"),
            include_str!("testdata/sets-EOE-skystinger-mutation.check"),
        ),
        ARCHER,
        SLOTH,
        GUIDE,
    ] {
        facts(&run(source, CaseCategory::Legal), check);
    }
}

#[test]
fn foundations_cover_keyword_filter_duration_and_paid_mana_limit() {
    facts(
        &run(KEYWORD_PUMP, CaseCategory::Legal),
        include_str!(
            "../../../compliance/cases/foundation/03-combat/source-blocks-keyword-pump-expires.check"
        ),
    );
    run(LIMITED_MANA, CaseCategory::Illegal);
    // Removing only the limit admits the same two paid activations. This
    // prevents lack of mana or an unsupported choice from satisfying refusal.
    run(
        &LIMITED_MANA.replace(" Activate only once each turn.", ""),
        CaseCategory::Legal,
    );
}

pub(crate) fn flying_block_pumps_deal_boosted_damage_and_expire() {
    for (source, alias, power, toughness, bonus) in PUMPERS {
        let flyer_counters = "counters = {\"+0/+1\": 18}";
        assert!(
            source.contains(flyer_counters),
            "printed flyer counter anchor"
        );
        // Aven Envoy has base toughness 2; make only the boosted blocker lethal.
        let source = source.replacen(
            flyer_counters,
            &format!("counters = {{\"+0/+1\": {}}}", power + bonus - 2),
            1,
        );
        let source = source.replace(
            "state {",
            "state { card \"Mountain\" as $draw { owner = B; zone = B.library; }",
        );
        let expired = append(
            &source,
            "A pass priority; B pass priority; A pass priority; B pass priority; A pass priority; B pass priority; A pass priority; B pass priority;",
        );
        facts(
            &run(&expired, CaseCategory::Legal),
            &format!(
                "$flyer.zone = A.graveyard;\n$ground.zone = battlefield;\n$flyer_{alias}.power = {power};\n$flyer_{alias}.toughness = {toughness};\n$ground_{alias}.power = {power};\nturn.number = 3;"
            ),
        );
    }
}

/// Replace a land line of a case and make sure that the text changes.
fn edit(source: &str, old: &str, new: &str) -> String {
    assert!(source.contains(old), "missing {old}\n{source}");
    source.replace(old, new)
}

pub(crate) fn archer_requires_green_and_discard_stacks_without_tapping_and_expires() {
    let body = "A pass priority; B activate $flyer_archer ability printed 2 choosing { discard = $discard; };";
    run(
        &actions(
            &edit(
                ARCHER.0,
                "card \"Forest\" as $b_forest_1",
                "card \"Wastes\" as $b_forest_1",
            ),
            body,
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            &ARCHER.0.replace("zone = B.hand", "zone = B.graveyard"),
            body,
        ),
        CaseCategory::Illegal,
    );
    let stacked = edit(
        ARCHER.0,
        "state {",
        "state { card \"Urza's Bauble\" as $second { owner = B; zone = B.hand; } card \"Forest\" as $b_forest_2 { owner = B; controller = B; zone = battlefield; }",
    );
    let stacked = actions(
        &stacked,
        &format!(
            "{body} A pass priority; B activate $flyer_archer ability printed 2 choosing {{ discard = $second; }}; A pass priority; B pass priority;"
        ),
    );
    facts(
        &run(&stacked, CaseCategory::Legal),
        "$flyer_archer.power = 2;\n$flyer_archer.toughness = 7;\n$flyer_archer.tapped = false;\n$discard.zone = B.graveyard;\n$second.zone = B.graveyard;\n$ground_archer.toughness = 3;",
    );
    let ending = ARCHER.0.replace(
        "phase = precombat_main; step = none",
        "phase = ending; step = end",
    );
    let expired = actions(
        &ending,
        &format!("{body} A pass priority; B pass priority;"),
    );
    facts(
        &run(&expired, CaseCategory::Legal),
        "$flyer_archer.toughness = 3;\n$discard.zone = B.graveyard;\nturn.number = 3;",
    );
}

pub(crate) fn sloth_requires_two_mana_ready_untapped_source_and_keeps_counter() {
    let body = "A pass priority; B activate $activated_sloth ability printed 2;";
    run(
        &actions(
            &edit(
                SLOTH.0,
                "card \"Wastes\" as $b_wastes_2 { owner = B; controller = B; zone = battlefield; }",
                "",
            ),
            body,
        ),
        CaseCategory::Illegal,
    );
    let fresh = SLOTH.0.replace("card \"Hungry Megasloth\" as $activated_sloth { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }", "card \"Hungry Megasloth\" as $activated_sloth { owner = B; controller = B; zone = battlefield; controlled_since = 1; }");
    run(&actions(&fresh, body), CaseCategory::Illegal);
    let repeat = actions(
        &edit(
            SLOTH.0,
            "state {",
            "state { card \"Wastes\" as $b_wastes_3 { owner = B; controller = B; zone = battlefield; } card \"Wastes\" as $b_wastes_4 { owner = B; controller = B; zone = battlefield; }",
        ),
        &format!("{body} A pass priority; B activate $activated_sloth ability printed 2;"),
    );
    run(&repeat, CaseCategory::Illegal);
    let ending = SLOTH.0.replace(
        "phase = precombat_main; step = none",
        "phase = ending; step = end",
    );
    let retained = actions(
        &ending,
        &format!("{body} A pass priority; B pass priority;"),
    );
    facts(
        &run(&retained, CaseCategory::Legal),
        "$activated_sloth.counter[\"+1/+1\"] = 1;\n$activated_sloth.power = 4;\n$activated_sloth.toughness = 4;\nturn.number = 3;",
    );
}

pub(crate) fn guide_pays_each_color_and_refuses_only_the_paid_repeat() {
    for color in ["white", "blue", "black", "red", "green"] {
        let colored = actions(
            GUIDE.0,
            &format!("B pass priority; A activate $guide ability printed 2 producing {color};"),
        );
        facts(
            &run(&colored, CaseCategory::Legal),
            &format!("A.mana[0].kind = {color};\nA.mana[0].amount = 1;\n$guide.tapped = false;"),
        );
    }
    let paid = edit(
        GUIDE.0,
        "state {",
        "state { card \"Wastes\" as $a_wastes_2 { owner = A; controller = A; zone = battlefield; }",
    );
    let repeat = actions(
        &paid,
        "B pass priority; A activate $guide ability printed 2 producing red; A activate $guide ability printed 2 producing blue;",
    );
    run(&repeat, CaseCategory::Illegal);
    // A distinct incarnation has its own limit and the same remaining payment.
    let independent = repeat.replace("state {", "state { card \"Scarecrow Guide\" as $other { owner = A; controller = A; zone = battlefield; }")
        .replace("A activate $guide ability printed 2 producing blue", "A activate $other ability printed 2 producing blue");
    run(&independent, CaseCategory::Legal);
    run(
        &actions(
            GUIDE.0,
            "B pass priority; A activate $guide ability printed 2 producing colorless;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            &edit(
                GUIDE.0,
                "card \"Wastes\" as $a_wastes_1 { owner = A; controller = A; zone = battlefield; }",
                "",
            ),
            "B pass priority; A activate $guide ability printed 2 producing red;",
        ),
        CaseCategory::Illegal,
    );
    let ending = GUIDE.0.replace("phase = precombat_main; step = none", "phase = ending; step = end")
        .replace("state {", "state { card \"Mountain\" as $payer { owner = A; controller = A; zone = battlefield; } card \"Mountain\" as $draw { owner = A; zone = A.library; }");
    let reset = actions(
        &ending,
        "B pass priority; A activate $guide ability printed 2 producing red; A cast $red as $spell targeting $guide; B pass priority; A pass priority; A pass priority; B pass priority; A activate $payer ability printed 1; A activate $guide ability printed 2 producing blue;",
    );
    facts(
        &run(&reset, CaseCategory::Legal),
        "$red.zone = A.graveyard;\n$guide.tapped = false;\n$payer.tapped = true;\nturn.number = 3;",
    );
}
