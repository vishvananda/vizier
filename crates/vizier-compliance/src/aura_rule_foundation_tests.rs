//! Native rule counterexamples for attachment selectors and captured combat/mana inputs.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Balduvian Bears",
            "Become the Pilot",
            "Bilbo's Deadly Slice",
            "Dawn Gryff",
            "Demystify",
            "Dwarven Trader",
            "Eager Cadet",
            "Forest",
            "Fortress Crab",
            "Giant Octopus",
            "Hope Against Hope",
            "Isamaru, Hound of Konda",
            "Mammoth Harness",
            "Merfolk of the Pearl Trident",
            "Raging Cougar",
            "Rip-Clan Crasher",
            "Shadow Glider",
            "Wind Drake",
        ])
        .unwrap()
    })
}

fn verify(relative: &str) -> Result<(), String> {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let source = std::fs::read_to_string(root.join(format!("{relative}.mtg"))).unwrap();
    let check = std::fs::read_to_string(root.join(format!("{relative}.check"))).unwrap();
    let parsed = parse_input(&source, relative).unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let expected = if check.starts_with("legal;") {
        CaseCategory::Legal
    } else {
        CaseCategory::Illegal
    };
    if expected == CaseCategory::Illegal && input.actions.len() > 1 {
        let mut prefix = input.clone();
        prefix
            .actions
            .pop()
            .expect("negative fixture has an attempted action");
        let before =
            execute_fixture(build_fixture(&prefix, pack.clone()).unwrap(), &prefix).unwrap();
        if before.report.category != CaseCategory::Legal {
            return Err(format!(
                "{relative}: refusal prefix failed: {:?}",
                before.report
            ));
        }
    }
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    if executed.report.category != expected {
        return Err(format!("{relative}: {:?}", executed.report));
    }
    if expected == CaseCategory::Legal {
        if !executed.report.replay_checked {
            return Err(format!("{relative}: no replay proof"));
        }
        let observation = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
        for assertion in check
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            if !observation.lines().any(|line| line == assertion) {
                return Err(format!("{relative}: missing {assertion}\n{observation}"));
            }
        }
    }
    Ok(())
}

fn verify_all(cases: &[&str]) {
    let failures = cases
        .iter()
        .filter_map(|case| verify(case).err())
        .collect::<Vec<_>>();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn reentry_restores_three_intrinsic_card_types() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/attachment-reentry-three-types-original.mtg"),
        include_str!("testdata/attachment-reentry-three-types-original.check"),
    );
}

#[test]
fn scoped_keyword_removal_and_captured_combat_opponents() {
    verify_all(&[
        "foundation/03-combat/aura-packet-blocking-grants-other",
        "foundation/03-combat/aura-packet-combat-grant-survives-aura",
        "foundation/03-combat/aura-packet-flying-removal-scoped",
        "foundation/03-combat/aura-packet-flying-restored",
    ]);
}

#[test]
fn owner_exception_and_commander_enchant_restriction() {
    verify_all(&[
        "foundation/03-combat/aura-packet-owner-evasion-owner",
        "foundation/03-combat/aura-packet-owner-evasion-other",
        "foundation/05-effects/aura-packet-noncommander-rejected",
        "foundation/05-effects/aura-packet-control-ends",
    ]);
}

pub(crate) fn live_creature_count_and_subtype_condition() {
    verify_all(&[
        "foundation/03-combat/aura-packet-nonhuman-no-keyword",
        "foundation/05-effects/aura-packet-count-foreign-host",
        "foundation/05-effects/aura-packet-count-updates",
        "foundation/05-effects/aura-packet-count-updates-and-ends",
    ]);
}

pub(crate) fn chosen_color_mana_uses_each_source_and_the_lands_controller() {
    verify_all(&[
        "foundation/04-mana/aura-packet-chosen-mana-repeated",
        "foundation/04-mana/aura-packet-chosen-mana-foreign",
        "foundation/04-mana/aura-packet-independent-colors",
        "foundation/04-mana/aura-packet-chosen-color-ends",
        "foundation/04-mana/aura-packet-nonmana-tap-no-trigger",
    ]);
}
