//! Recipient impact: composes existing source-entry triggers, Treasure creation
//! and mana costs, and the source's blocker-count prohibition. No new shape.
//! Owners: `compiler_triggers`, `token_creation`, mana evaluation, `combat_blocker_count`.
//! Proof: `set.SPM.professional-wrestler`, `foundation.effects.treasure_created_and_spent`,
//! `foundation.effects.treasure_artifact_characteristics`, and
//! `foundation.combat.blocker_limit_allows_one` / `foundation.combat.blocker_limit_rejects_two`.
//! Native evidence alone is not `PlayerView` admission; integration certification
//! remains unverified without a source-bound report from the unified checkout.

use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const SOURCE: &str = include_str!("testdata/spm-professional-wrestler-original.mtg");

fn run(source: &str, count: usize, legal: bool, path: ExecutionPath) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Professional Wrestler",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let mut parsed = parse_input(source, "professional-wrestler-review.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result =
        execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path).unwrap();
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{path:?}: {:?}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let committed = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..committed]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert_eq!(result.report.diagnostic.as_deref(), Some("illegal_blocker"));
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

pub(crate) fn assert_oracle_behavior() {
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        entry_timing_and_count(path);
        blocker_limit(path);
        treasure_colors(path);
    }
}

fn entry_timing_and_count(path: ExecutionPath) {
    for count in [1, 3] {
        let output = run(SOURCE, count, true, path);
        assert!(!output.contains("$created_token_"), "{output}");
    }
    let once = run(SOURCE, 5, true, path);
    facts(
        &once,
        &[
            "$entrant1.zone = battlefield;",
            "$created_token_1.zone = battlefield;",
        ],
    );
    assert!(!once.contains("$created_token_2"), "{once}");
    let twice = run(SOURCE, 10, true, path);
    facts(
        &twice,
        &[
            "$entrant2.zone = battlefield;",
            "$created_token_1.zone = battlefield;",
            "$created_token_2.zone = battlefield;",
            "$created_token_1.tapped = false;",
            "$created_token_2.tapped = false;",
        ],
    );
    assert!(!twice.contains("$created_token_3"), "{twice}");
    let spent = run(SOURCE, 11, true, path);
    facts(
        &spent,
        &[
            "$created_token_1.zone = battlefield;",
            "stack.objects = [];",
        ],
    );
    assert!(!spent.contains("$created_token_2"), "{spent}");
}

fn blocker_limit(path: ExecutionPath) {
    let blocked = run(SOURCE, usize::MAX, true, path);
    facts(
        &blocked,
        &[
            "$attacker.damage = 1;",
            "$first.damage = 4;",
            "B.life = 20;",
        ],
    );
    let two = SOURCE.replace(
        "B block [$first -> $attacker];",
        "B block [$first -> $attacker, $second -> $attacker];",
    );
    run(&two, usize::MAX, false, path);
    let unblocked = SOURCE.replace("B block [$first -> $attacker];", "B block [];");
    facts(&run(&unblocked, usize::MAX, true, path), &["B.life = 16;"]);
}

fn treasure_colors(path: ExecutionPath) {
    for color in ["white", "blue", "black", "red", "green"] {
        let source = SOURCE
            .replace("mana_cost = [blue 1]", &format!("mana_cost = [{color} 1]"))
            .replace("producing blue", &format!("producing {color}"));
        facts(
            &run(&source, usize::MAX, true, path),
            &[
                "$payment.zone = A.graveyard;",
                "$drawn.zone = A.hand;",
                "A.cards_drawn = 1;",
            ],
        );
    }
}
