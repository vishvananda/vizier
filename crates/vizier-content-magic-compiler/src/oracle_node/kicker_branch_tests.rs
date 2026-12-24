use super::CompilePath;

fn compile(
    id: &str,
    name: &str,
    mana: &str,
    text: &str,
) -> (CompilePath, Result<crate::CompiledCard, String>) {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":id,"name":name,"layout":"normal","mana_cost":mana,"type_line":"Sorcery",
        "oracle_text":text,"keywords":["Kicker"]
    }))
    .unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    (path, result.map_err(|error| format!("{error:?}")))
}

#[test]
fn kicker_branches_share_definitions_contributions_and_selections() {
    for (id, name, mana, text) in [
        (
            "bbbb80bd-76fa-4155-929b-4a3565d1cb35",
            "Saproling Migration",
            "{1}{G}",
            "Kicker {4}\nCreate two 1/1 green Saproling creature tokens. If this spell was kicked, create four of those tokens instead.",
        ),
        (
            "1954994f-17bf-4ea5-af72-60f9bfcb6569",
            "Breath of Darigaaz",
            "{1}{R}",
            "Kicker {2}\nBreath of Darigaaz deals 1 damage to each creature without flying and each player. If this spell was kicked, it deals 4 damage to each creature without flying and each player instead.",
        ),
        (
            "f0b24d59-b3f4-47e6-befd-40a25ad976e2",
            "Strength of the Coalition",
            "{G}",
            "Kicker {2}{W}\nTarget creature you control gets +2/+2 until end of turn. If this spell was kicked, put a +1/+1 counter on each creature you control.",
        ),
        (
            "aa597788-4149-48b8-9f43-8c0de063eb68",
            "Runic Shot",
            "{1}{W}",
            "Kicker {U}\nDestroy target tapped creature. If this spell was kicked, scry 2.",
        ),
    ] {
        let (path, result) = compile(id, name, mana, text);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let compiled = result.unwrap();
        assert!(compiled.kicker_costs[0].is_some(), "{name}");
        assert!(
            matches!(
                compiled.abilities[0].program.operations.as_slice(),
                [
                    vizier_rules::Operation::Query {
                        kind: vizier_rules::QueryKind::SpellWasKicked,
                        ..
                    },
                    vizier_rules::Operation::If { .. },
                    vizier_rules::Operation::Return
                ]
            ),
            "{name}"
        );
    }
}

/// Rules 601.2b and 601.2c: the kicker is chosen before the targets, so arms
/// that differ in targets or contributions are two announced forms.
#[test]
fn kicker_branches_with_other_announcements_are_two_forms() {
    for (name, text, targets) in [
        // Each form has its own continuous contributions.
        (
            "Bold Defense",
            "Kicker {3}{W}\nCreatures you control get +1/+1 until end of turn. If this spell was kicked, instead creatures you control get +2/+2 and gain first strike until end of turn.",
            [0, 0],
        ),
        // The kicked cast announces another target.
        (
            "Jilt",
            "Kicker {1}{R}\nReturn target creature to its owner's hand. If this spell was kicked, it deals 2 damage to another target creature.",
            [1, 2],
        ),
        // The kicked cast announces another target, whatever its cost is.
        (
            "Falling Timber",
            "Kicker—Sacrifice a land.\nPrevent all combat damage target creature would deal this turn. If this spell was kicked, prevent all combat damage another target creature would deal this turn.",
            [1, 2],
        ),
    ] {
        let (_, result) = compile("00000000-0000-4000-8000-00000000be21", name, "{1}{R}", text);
        let card = result.unwrap_or_else(|error| panic!("{name}: {error}"));
        let choice = card
            .abilities
            .iter()
            .find_map(|ability| ability.spec.mode_choice.as_ref())
            .unwrap_or_else(|| panic!("forms of {name}"));
        assert_eq!(
            choice.extension.branch,
            Some(crate::CastingBranchSpec::Kicker),
            "{name}"
        );
        assert_eq!(
            choice
                .modes
                .iter()
                .map(|mode| mode.targets.len())
                .collect::<Vec<_>>(),
            targets,
            "{name}"
        );
    }
}

/// The engine links one created trigger to the whole ability, so a form
/// cannot own a delayed trigger of its own.
#[test]
fn kicker_branches_refuse_inexact_joins() {
    let (_, result) = compile(
        "00000000-0000-4000-8000-00000000be22",
        "Delayed Probe",
        "{1}{R}",
        "Kicker {2}\nDestroy target creature. If this spell was kicked, destroy target artifact and draw a card at the beginning of the next turn's upkeep.",
    );
    assert!(result.is_err());
}
