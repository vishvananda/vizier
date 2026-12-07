//! Recipient impact: existing kicker choices, convoke payments, kicked-entry
//! replacements, counter-qualified keyword grants, combat restrictions, targeting,
//! and self-pump modifiers compose without new representations. Owners remain
//! the ordinary compiler, MTG casting/combat/targeting and countered-creatures
//! evaluators. The eight set IDs below and their negative probes exercise initial
//! views, payment, stack resolution and combat through both recipients, including
//! wire round trips and independent roots. Unified integration admission remains
//! unverified; this evidence is bound to the current checkout.

use crate::{
    CaseCategory, CasePackCompiler, ComplianceErrorKind, ExecutionPath, build_fixture,
    elaborate_input, execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const CASES: &[(&str, &str)] = &[
    ("Kavu Primarch", source!("FUT/kavu-primarch")),
    ("Gnarlid Colony", source!("ZNR/gnarlid-colony")),
    ("Ghastly Gloomhunter", source!("ZNR/ghastly-gloomhunter")),
    ("Cragplate Baloth", source!("ZNR/cragplate-baloth")),
    ("Viashino Branchrider", source!("DMU/viashino-branchrider")),
    ("Aether Figment", source!("ZEN/aether-figment")),
    ("Baloth Gorger", source!("DOM/baloth-gorger")),
    ("Vodalian Serpent", source!("INV/vodalian-serpent")),
];
const PATHS: [ExecutionPath; 2] = [ExecutionPath::Native, ExecutionPath::PlayerView];

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        let mut names = CASES.iter().map(|(name, _)| *name).collect::<Vec<_>>();
        names.extend(["Plains", "Island", "Swamp", "Mountain", "Forest"]);
        CasePackCompiler::for_named_cards(&names).unwrap()
    })
}

fn run(source: &str, path: ExecutionPath, legal: bool) -> String {
    let source = if path == ExecutionPath::PlayerView {
        source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
    } else {
        source.to_owned()
    };
    let parsed = parse_input(&source, "kicked-entry-review.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    if !legal && input.actions.len() > 1 {
        // Prove the prefix so an early recipient refusal cannot hide a setup fault.
        let mut prefix = input.clone();
        prefix.actions.pop();
        let result =
            execute_fixture_with_path(build_fixture(&prefix, pack.clone()).unwrap(), &prefix, path)
                .unwrap();
        assert_eq!(
            result.report.category,
            CaseCategory::Legal,
            "{:?}",
            result.report
        );
        assert_eq!(result.report.outcomes.len(), prefix.actions.len());
        assert!(result.report.replay_checked);
    }
    let result = match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)
    {
        Ok(result) => result,
        Err(error) => {
            assert!(!legal, "{path:?}: {error:?}\n{source}");
            assert_eq!(path, ExecutionPath::PlayerView, "{error:?}\n{source}");
            assert_eq!(
                error.kind(),
                ComplianceErrorKind::RecipientRejected,
                "{error:?}"
            );
            return String::new();
        }
    };
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{path:?}: {:?}\n{source}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let accepted = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..accepted]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                ActionResult::Committed | ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            ActionResult::Rejected
        );
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn append(source: &str, body: &str) -> String {
    format!("{} {body} }}", source.trim_end().strip_suffix('}').unwrap())
}

fn check_card(index: usize) {
    let source = CASES[index].1;
    let native = run(source, ExecutionPath::Native, true);
    let recipient = run(source, ExecutionPath::PlayerView, true);
    assert_eq!(native, recipient);
    check_kicker(index);
}

pub(crate) fn kavu_primarch() {
    check_card(0);
}
pub(crate) fn gnarlid_colony() {
    check_card(1);
}
pub(crate) fn ghastly_gloomhunter() {
    check_card(2);
}
pub(crate) fn cragplate_baloth() {
    check_card(3);
}
pub(crate) fn viashino_branchrider() {
    check_card(4);
}
pub(crate) fn aether_figment() {
    check_card(5);
}
pub(crate) fn baloth_gorger() {
    check_card(6);
}
pub(crate) fn vodalian_serpent() {
    check_card(7);
}

fn check_kicker(card_index: usize) {
    // Exact normal and kicked costs; short is one mana below the kicked total.
    for (index, normal, kicked, short, base, counters) in [
        (
            0,
            "colorless: 3, green: 1",
            "colorless: 7, green: 1",
            "colorless: 6, green: 1",
            3,
            4,
        ),
        (
            1,
            "colorless: 1, green: 1",
            "colorless: 3, green: 2",
            "colorless: 3, green: 1",
            2,
            2,
        ),
        (
            2,
            "colorless: 1, black: 1",
            "colorless: 4, black: 2",
            "colorless: 4, black: 1",
            1,
            2,
        ),
        (
            3,
            "colorless: 5, green: 2",
            "colorless: 7, green: 3",
            "colorless: 7, green: 2",
            6,
            4,
        ),
        (
            4,
            "red: 1",
            "colorless: 2, red: 1, green: 1",
            "colorless: 2, red: 1",
            1,
            2,
        ),
        (
            5,
            "colorless: 1, blue: 1",
            "colorless: 4, blue: 1",
            "colorless: 3, blue: 1",
            1,
            2,
        ),
        (
            6,
            "colorless: 2, green: 2",
            "colorless: 6, green: 2",
            "colorless: 5, green: 2",
            4,
            3,
        ),
        (
            7,
            "colorless: 3, blue: 1",
            "colorless: 5, blue: 1",
            "colorless: 4, blue: 1",
            2,
            4,
        ),
    ] {
        if index != card_index {
            continue;
        }
        let (name, canonical) = CASES[index];
        let header = canonical.split_once("definitions {").map_or_else(
            || canonical.split_once("state {").unwrap().0,
            |(header, _)| header,
        );
        for path in PATHS {
            for (mana, choice, expected) in [
                (normal, "", base),
                (kicked, " choosing { choice 0 = true; }", base + counters),
            ] {
                let source = format!(
                    "{header}state {{ card \"{name}\" as $subject {{ owner = A; zone = hand; }} mana A = {{ {mana} }}; }} actions {{ A cast $subject{choice}; }}"
                );
                let output = run(&source, path, true);
                facts(
                    &output,
                    &[
                        "$subject.zone = battlefield;",
                        &format!("$subject.power = {expected};"),
                        &format!("$subject.toughness = {expected};"),
                    ],
                );
                if choice.is_empty() {
                    assert!(!output.contains("$subject.counter[\"+1/+1\"]"), "{output}");
                } else {
                    facts(
                        &output,
                        &[&format!("$subject.counter[\"+1/+1\"] = {counters};")],
                    );
                }
            }
            let source = format!(
                "{header}state {{ card \"{name}\" as $subject {{ owner = A; zone = hand; }} mana A = {{ {short} }}; }} actions {{ A cast $subject choosing {{ choice 0 = true; }}; }}"
            );
            run(&source, path, false);
        }
    }
}

pub(crate) fn evasion_hexproof_and_island_restrictions_reject_the_exact_illegal_action() {
    for path in PATHS {
        let serpent = CASES[7].1;
        run(
            &serpent
                .replace(
                    "owner = B; zone = battlefield;",
                    "owner = A; zone = battlefield;",
                )
                .replace(
                    "A attack [$serpent] at B;",
                    "A attack [$serpent] at B hold;",
                ),
            path,
            false,
        );
        let figment = CASES[5].1;
        run(
            &actions(
                figment,
                "A cast $figment choosing { choice 0 = true; }; A attack [$figment] at B hold; B block [$blocker -> $figment];",
            ),
            path,
            false,
        );
        let gloom = CASES[2]
            .1
            .replace("card \"Aven Skirmisher\"", "card \"Eager Cadet\"");
        run(
            &actions(
                &gloom,
                "A cast $kicked choosing { choice 0 = true; }; A attack [$kicked] at B hold; B block [$flyer -> $kicked];",
            ),
            path,
            false,
        );
        let baloth = CASES[3]
            .1
            .replace("colorless: 7, green: 3", "colorless: 8, green: 3, black: 2")
            .replace("colorless: 2, blue: 2", "colorless: 2, black: 2");
        run(
            &actions(
                &baloth,
                "A cast $baloth choosing { choice 0 = true; }; A pass priority; B cast \"Murder\" as $removal targeting $baloth;",
            ),
            path,
            false,
        );
        // Hexproof still allows its controller's targeted spell.
        let output = run(
            &actions(
                &baloth,
                "A cast $baloth choosing { choice 0 = true; }; A cast \"Murder\" as $removal targeting $baloth;",
            ),
            path,
            true,
        );
        facts(&output, &["$baloth.zone = A.graveyard;"]);
    }
}

pub(crate) fn repeated_pump_expires() {
    for path in PATHS {
        let rider = CASES[4].1.replace(
            "state {",
            "state { card \"Island\" as $draw { owner = B; zone = library; }",
        );
        let output = run(&append(&rider, "B attack [] at A;"), path, true);
        facts(
            &output,
            &[
                "$rider.power = 3;",
                "$rider.toughness = 3;",
                "$rider.counter[\"+1/+1\"] = 2;",
                "B.life = 13;",
                "turn.active_player = B;",
            ],
        );
    }
}

pub(crate) fn counter_grant_filters_and_ends_on_departure() {
    for path in PATHS {
        let colony = CASES[1]
            .1
            .replace(
                "state {",
                r#"definitions {
  card @probe {
    name = "Generic Trample Probe";
    types = [instant];
    abilities { spell deal_damage_each 1 creature without_keyword trample and_players; }
  }
}
state {
  card "Balduvian Bears" as $enemy { owner = B; zone = battlefield; counters = {"+1/+1": 1}; }"#,
            )
            .replace(
                "colorless: 5, green: 3, white: 1",
                "colorless: 5, green: 3, black: 2, white: 1",
            );
        let body =
            "A cast $kicked choosing { choice 0 = true; }; A cast $plain; A cast @probe as $probe;";
        let output = run(&actions(&colony, body), path, true);
        facts(
            &output,
            &[
                "$kicked.damage = 0;",
                "$plain.damage = 1;",
                "$ally.damage = 1;",
                "$enemy.damage = 1;",
            ],
        );
        let output = run(
            &actions(
                &colony,
                &format!(
                    "{body} A cast \"Murder\" as $remove targeting $kicked; A cast @probe as $second;"
                ),
            ),
            path,
            true,
        );
        facts(
            &output,
            &["$kicked.zone = A.graveyard;", "$plain.zone = A.graveyard;"],
        );
    }
}
