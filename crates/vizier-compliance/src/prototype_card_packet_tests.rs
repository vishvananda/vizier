//! Recipient impact: these cards compose existing prototype faces, keywords,
//! source-entry draws, temporary self pumps and untap effects. No new shape.
//! Owners: compiler prototype lowering, alternate-form casting, combat keywords,
//! continuous effects, source-entry triggers and turn untap restrictions.
//! The three set.BRO cases below cover positive behavior; derived counterexamples
//! cover colored payment, flying blockers and source-only triggers on both paths.
//! Local recipient evidence is not unified integration admission certification.
use crate::{
    CaseCategory, CasePackCompiler, ComplianceErrorKind, ExecutionPath, build_fixture,
    elaborate_input, execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! case {
    ($name:literal) => {
        (
            include_str!(concat!(
                "../../../compliance/cases/sets/BRO/",
                $name,
                ".mtg"
            )),
            include_str!(concat!(
                "../../../compliance/cases/sets/BRO/",
                $name,
                ".check"
            )),
        )
    };
}
const THRESHER: (&str, &str) = case!("combat-thresher");
const DRAGON: (&str, &str) = case!("fallaji-dragon-engine");
const COLOSSUS: (&str, &str) = case!("depth-charge-colossus");
const PROBE_THRESHER: (&str, &str) = (
    include_str!("testdata/combat-thresher-probe.mtg"),
    include_str!("testdata/combat-thresher-probe.check"),
);
const PROBE_DRAGON: (&str, &str) = (
    include_str!("testdata/fallaji-dragon-engine-probe.mtg"),
    include_str!("testdata/fallaji-dragon-engine-probe.check"),
);
const PROBE_COLOSSUS: (&str, &str) = (
    include_str!("testdata/depth-charge-colossus-probe.mtg"),
    include_str!("testdata/depth-charge-colossus-probe.check"),
);

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Combat Thresher",
            "Fallaji Dragon Engine",
            "Depth Charge Colossus",
            "Steel Wall",
            "Utopia Tree",
            "Devoted Hero",
            "Ornithopter",
            "Urza's Bauble",
            "Unsummon",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, expected: CaseCategory) -> String {
    let parsed = parse_input(source, "prototype-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut outputs = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        if let Err(error) = &result
            && path == ExecutionPath::PlayerView
            && expected == CaseCategory::Illegal
            && error.kind() == ComplianceErrorKind::RecipientRejected
        {
            // Admission refusal alone cannot prove that the setup was supported.
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            if prefix.actions.is_empty() {
                prefix.actions =
                    parse_input(&actions(source, "A pass priority;"), "initial-root.mtg")
                        .unwrap()
                        .actions;
            }
            let mut prefixes = Vec::new();
            for prefix_path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
                let executed = execute_fixture_with_path(
                    build_fixture(&prefix, pack.clone()).unwrap(),
                    &prefix,
                    prefix_path,
                )
                .unwrap();
                assert_eq!(executed.report.category, CaseCategory::Legal);
                assert!(executed.report.replay_checked);
                prefixes
                    .push(serialize_observation(&observe(&executed, &prefix).unwrap()).unwrap());
            }
            assert_eq!(prefixes[0], prefixes[1]);
            continue;
        }
        let executed = result.unwrap_or_else(|error| panic!("{path:?}: {error}\n{source}"));
        assert_eq!(
            executed.report.category, expected,
            "{path:?}: {:?}",
            executed.report
        );
        let outcomes = &executed.report.outcomes;
        assert_eq!(outcomes.len(), input.actions.len());
        let committed = outcomes.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(outcomes[..committed].iter().all(|outcome| matches!(
            outcome.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )));
        if expected == CaseCategory::Illegal {
            assert_eq!(
                outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        } else {
            assert!(executed.report.replay_checked);
        }
        outputs.push(serialize_observation(&observe(&executed, &input).unwrap()).unwrap());
    }
    if outputs.len() == 2 {
        assert_eq!(outputs[0], outputs[1]);
    }
    outputs.remove(0)
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn mana(source: &str, amount: &str) -> String {
    let (before, rest) = source.split_once("mana A = ").unwrap();
    let (_, after) = rest.split_once(';').unwrap();
    format!("{before}mana A = {{ {amount} }};{after}")
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn assert_case((source, check): (&str, &str)) {
    let output = run(source, CaseCategory::Legal);
    for fact in check
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        facts(&output, &[fact]);
    }
}

fn combat_thresher_matches_both_paths_and_replay() {
    assert_case(THRESHER);
}

fn fallaji_dragon_engine_matches_both_paths_and_replay() {
    assert_case(DRAGON);
}

fn depth_charge_colossus_matches_both_paths_and_replay() {
    assert_case(COLOSSUS);
}

fn repeated_pumps_affect_only_their_source_on_both_faces() {
    let (prefix, _) = PROBE_DRAGON.0.split_once("  A attack [$dragon]").unwrap();
    let output = run(&format!("{prefix}}}\n"), CaseCategory::Legal);
    facts(
        &output,
        &[
            "$dragon.power = 7;",
            "$dragon.toughness = 5;",
            "$prototype.power = 3;",
            "$prototype.toughness = 3;",
        ],
    );
    let output = run(
        &actions(
            PROBE_DRAGON.0,
            "A cast $prototype face back;\nA activate $prototype ability printed 2;\nA activate $prototype ability printed 2;",
        ),
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$dragon.power = 5;",
            "$prototype.power = 3;",
            "$prototype.toughness = 3;",
        ],
    );
}

fn paid_untap_is_retained_and_repeatable_without_a_tap_cost() {
    let (prefix, _) = PROBE_COLOSSUS
        .0
        .split_once("  A cast @tap as $retap")
        .unwrap();
    let source = mana(prefix, "colorless: 25, blue: 2");
    let output = run(
        &format!(
            "{source}  A activate $prototype ability printed 2;\n  A activate $prototype ability printed 2;\n}}\n"
        ),
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$subject.tapped = false;",
            "$prototype.tapped = false;",
            "$ordinary.tapped = true;",
        ],
    );
}

fn prototype_requires_its_colored_mana_and_normal_cast_requires_full_cost() {
    for (source, full, cost) in [
        (PROBE_THRESHER.0, "$full", 7),
        (PROBE_DRAGON.0, "$dragon", 8),
        (PROBE_COLOSSUS.0, "$full", 9),
    ] {
        let source = if full == "$dragon" {
            source.replace("as $dragon { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }", "as $dragon { owner = A; zone = hand; }")
        } else {
            source.to_owned()
        };
        // The printed turn-advance witness can otherwise supply any color
        // while the pool is deliberately missing the prototype's colored pip.
        let tree = "card \"Utopia Tree\" as $advance_a {";
        if cost == 7 {
            assert!(source.contains(tree), "printed mana-source anchor");
            let output = run(
                &actions(
                    &mana(&source, "colorless: 100"),
                    "A cast $prototype face back;",
                ),
                CaseCategory::Legal,
            );
            facts(&output, &["$prototype.zone = battlefield;"]);
        }
        let source = if source.contains(tree) {
            source.replacen(
                tree,
                "card \"Utopia Tree\" as $advance_a { tapped = true;",
                1,
            )
        } else {
            source
        };
        run(
            &actions(
                &mana(&source, "colorless: 100"),
                "A cast $prototype face back;",
            ),
            CaseCategory::Illegal,
        );
        run(
            &actions(
                &mana(&source, &format!("colorless: {}", cost - 1)),
                &format!("A cast {full};"),
            ),
            CaseCategory::Illegal,
        );
        let output = run(
            &actions(
                &mana(&source, &format!("colorless: {cost}")),
                &format!("A cast {full};"),
            ),
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                &format!("{full}.zone = battlefield;"),
                &format!("{full}.colors = [];"),
                &format!(
                    "{full}.power = {};",
                    if full == "$dragon" {
                        5
                    } else if cost == 7 {
                        3
                    } else {
                        9
                    }
                ),
            ],
        );
    }
}

fn both_flying_faces_reject_a_ground_blocker_after_setup() {
    run(
        &actions(
            PROBE_DRAGON.0,
            "A attack [$dragon] at B hold;\nB block [$ground -> $dragon];",
        ),
        CaseCategory::Illegal,
    );
    let source = PROBE_DRAGON
        .0
        .replace("B attack [$ground] at A;", "B attack [] at A;")
        .replace(
            "A attack [$dragon, $prototype] at B;",
            "A attack [$prototype] at B hold;\nB block [$ground -> $prototype];",
        );
    run(&source, CaseCategory::Illegal);
}

fn entry_draws_only_for_each_entering_thresher() {
    let source = mana(PROBE_THRESHER.0, "colorless: 10, white: 1");
    let output = run(
        &actions(
            &source,
            "A cast $full;\nA cast $prototype face back;\nA cast \"Steel Wall\" as $other;",
        ),
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "A.cards_drawn = 2;",
            "B.cards_drawn = 0;",
            "$a_draw.zone = A.library;",
            "$other.zone = battlefield;",
            "stack.objects = [];",
        ],
    );
}

fn leaving_the_battlefield_restores_normal_characteristics() {
    for (source, power, toughness) in [
        (PROBE_THRESHER.0, 3, 3),
        (PROBE_DRAGON.0, 5, 5),
        (PROBE_COLOSSUS.0, 9, 9),
    ] {
        let source = if source.contains("blue: 2") {
            source.replacen("blue: 2", "blue: 3", 1)
        } else if source.contains("blue: 1") {
            source.replacen("blue: 1", "blue: 2", 1)
        } else {
            source.replacen("mana A = {", "mana A = { blue: 1, ", 1)
        };
        let output = run(
            &actions(
                &source,
                "A cast $prototype face back;\nA cast \"Unsummon\" as $bounce targeting $prototype;",
            ),
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                "$prototype.zone = A.hand;",
                "$prototype.colors = [];",
                &format!("$prototype.power = {power};"),
                &format!("$prototype.toughness = {toughness};"),
            ],
        );
    }
}

fn activated_costs_cannot_be_reused_or_underpaid() {
    run(
        &actions(
            &mana(PROBE_DRAGON.0, "colorless: 3"),
            "A activate $dragon ability printed 2;\nA activate $dragon ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            &mana(PROBE_DRAGON.0, "colorless: 5, red: 1"),
            "A cast $prototype face back;\nA activate $prototype ability printed 2;\nA activate $prototype ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            &mana(PROBE_COLOSSUS.0, "colorless: 2"),
            "A activate $subject ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            &mana(PROBE_COLOSSUS.0, "colorless: 6, blue: 2"),
            "A cast $prototype face back;\nA activate $prototype ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
}

pub(crate) fn assert_card_contracts() {
    combat_thresher_matches_both_paths_and_replay();
    fallaji_dragon_engine_matches_both_paths_and_replay();
    depth_charge_colossus_matches_both_paths_and_replay();
    repeated_pumps_affect_only_their_source_on_both_faces();
    paid_untap_is_retained_and_repeatable_without_a_tap_cost();
    prototype_requires_its_colored_mana_and_normal_cast_requires_full_cost();
    both_flying_faces_reject_a_ground_blocker_after_setup();
    entry_draws_only_for_each_entering_thresher();
    leaving_the_battlefield_restores_normal_characteristics();
    activated_costs_cannot_be_reused_or_underpaid();
}
