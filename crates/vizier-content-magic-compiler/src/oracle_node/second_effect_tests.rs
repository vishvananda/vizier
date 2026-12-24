//! A second continuous effect creates only its own contributions.
use crate::oracle_node::CompilePath;
use vizier_content_magic::continuous_group::continuous_group;
use vizier_rules::{ActionKind, Operation};

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cb98",
        "name": "Second Effect Witness", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Instant", "oracle_text": text
    }))
    .unwrap()
}

/// The group of each capture that the operations write, and of each creation
/// the group written last before it.
fn creations(operations: &[Operation], last: &mut u16, found: &mut Vec<u16>) {
    for operation in operations {
        if let Operation::Capture { capture_tag, .. } = operation {
            *last = continuous_group(*capture_tag);
        } else if let Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        } = operation
        {
            found.push(*last);
        } else if let Operation::ForEach { operations, .. } = operation {
            creations(operations, last, found);
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            creations(then_operations, last, found);
            creations(else_operations, last, found);
        }
    }
}

/// Compile one card, check its catalog, and give the group of each creation
/// and of each contribution program.
fn groups(text: &str) -> (Vec<u16>, Vec<u16>) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(text);
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&card)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let mut found = Vec::new();
    creations(&ability.program.operations, &mut 0, &mut found);
    let programs = ability
        .continuous_programs
        .iter()
        .map(|program| {
            let group = continuous_group(program.captures[0].tag);
            assert!(
                program
                    .captures
                    .iter()
                    .all(|capture| continuous_group(capture.tag) == group),
                "{text}: {program:?}"
            );
            group
        })
        .collect();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    (found, programs)
}

#[test]
fn each_later_effect_captures_in_its_own_range() {
    for (text, count) in [
        (
            "Target creature gets +1/+1 until end of turn. It gains flying until end of turn.",
            2,
        ),
        (
            "Target creature gets +1/+1 until end of turn. Target creature gains flying until end of turn.",
            2,
        ),
        (
            "Target creature gains flying until end of turn. Creatures you control get +1/+1 until end of turn.",
            2,
        ),
        (
            "Creatures you control get +1/+1 until end of turn. White creatures you control gain first strike until end of turn. Target creature gets -2/-2 until end of turn.",
            3,
        ),
    ] {
        let (found, programs) = groups(text);
        let expected: Vec<u16> = (0..count).collect();
        assert_eq!(found, expected, "{text}");
        assert_eq!(programs, expected, "{text}");
    }
}

#[test]
fn control_and_haste_stay_one_creation_before_a_pump() {
    let (found, programs) = groups(
        "Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn. It gets +2/+0 until end of turn.",
    );
    assert_eq!(found, [0, 1]);
    assert_eq!(programs, [0, 0, 1]);
}

#[test]
fn a_repeated_pump_still_shares_the_first_range() {
    let (found, programs) = groups(
        "Target creature gets +1/+1 until end of turn. Target creature gets -1/-1 until end of turn.",
    );
    assert_eq!(found, [0, 0]);
    assert_eq!(programs, [0]);
}

#[test]
fn a_later_effect_reads_what_the_earlier_ones_changed() {
    for text in [
        // The first effect changes the power that selects the second set.
        "Target creature gets +2/+0 until end of turn. Creatures with power 4 or greater gain flying until end of turn.",
        // The first effect changes who controls a member of the second set.
        "Gain control of target creature until end of turn. Creatures you control get +1/+1 until end of turn.",
        // The first effect grants the keyword that selects the second set.
        "Target creature gains flying until end of turn. Creatures with flying get +1/+1 until end of turn.",
    ] {
        let (found, programs) = groups(text);
        assert_eq!(found, [0, 1], "{text}");
        assert_eq!(programs, [0, 1], "{text}");
    }
}

#[test]
fn a_later_effect_links_its_granted_ability() {
    let (found, programs) = groups(
        "Target creature gets +1/+1 until end of turn. Target creature gains prowess until end of turn.",
    );
    assert_eq!(found, [0, 1]);
    assert_eq!(programs, [0, 1]);
}
