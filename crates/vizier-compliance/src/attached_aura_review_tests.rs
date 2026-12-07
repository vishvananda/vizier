//! Recipient impact: color/controller target conjunctions and attached land
//! characteristics compose existing shapes. The new artifact name-group action
//! and Aura sacrifice replacement extend the typed rules and destruction hooks.
//! Proof: `foundation.auras.enchant_green_{wrong_color,wrong_type,pump_sacrifice}`,
//! `foundation.auras.attached_land_{animation,sacrifice_indestructible,replacement_choice,indestructible_expires}`,
//! `foundation.auras.attached_artifact_{copy_win,copy_below_threshold,other_name_group}`.
//! Native replay and artifact round trips are checked. Recipient admission,
//! serialized views and independent recipient roots remain unverified on this lane.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

fn assert_case(source: &str, expected: &str) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap()
    });
    let parsed = parse_input(source, "attached-aura-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    let legal = expected.starts_with("legal;");
    assert_eq!(
        executed.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}\n{source}",
        executed.report
    );
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    if legal {
        assert!(executed.report.replay_checked);
    }
    let actual = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
    for fact in expected
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;" && *line != "illegal;")
    {
        assert!(
            actual.lines().any(|line| line == fact),
            "missing {fact}:\n{}",
            actual
                .lines()
                .filter(|line| line.starts_with("$created")
                    || line.starts_with("result.")
                    || line.starts_with("turn.")
                    || line.starts_with("priority.")
                    || line.starts_with("action[")
                    || line.starts_with("stack."))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

pub(crate) fn assert_contract() {
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/enchant-green-wrong-color.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/enchant-green-wrong-color.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/enchant-green-wrong-type.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/enchant-green-wrong-type.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/enchant-green-pump-sacrifice.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/enchant-green-pump-sacrifice.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-spirit-animation.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-spirit-animation.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-sacrifice-indestructible.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-sacrifice-indestructible.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-replacement-choice.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-replacement-choice.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-indestructible-expires.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-indestructible-expires.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-artifact-copy-win.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-artifact-copy-win.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-artifact-copy-below-threshold.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-artifact-copy-below-threshold.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-artifact-other-name-group.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-artifact-other-name-group.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-copy-after-artifact-departure.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-copy-after-artifact-departure.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-copy-after-aura-departure.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-copy-after-aura-departure.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/enchant-artifact-rejects-opponent.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/enchant-artifact-rejects-opponent.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-lethal-damage.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-lethal-damage.check"
        ),
    );
    assert_case(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-copy-uses-current-attachment.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-copy-uses-current-attachment.check"
        ),
    );
}
