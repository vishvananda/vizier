use vizier_content_magic::{PlayerRuleContribution, decode_player_rule_contribution};

use super::CompilePath;

fn compile(
    name: &str,
    type_line: &str,
    mana_cost: &str,
    text: &str,
) -> (CompilePath, String, Vec<PlayerRuleContribution>) {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"8aed54cb-d1bb-45ad-adbe-38e55d84ff31",
        "name":name, "layout":"normal", "type_line":type_line,
        "oracle_text":text, "mana_cost":mana_cost, "keywords":[]
    }))
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    match result {
        Ok(card) => {
            let contributions = card
                .abilities
                .iter()
                .flat_map(|ability| ability.continuous_programs.iter())
                .map(|program| decode_player_rule_contribution(program).unwrap().1)
                .collect();
            (path, String::new(), contributions)
        }
        Err(error) => (path, format!("{error:?}"), Vec::new()),
    }
}

#[test]
fn a_resolving_prohibition_holds_the_static_rule() {
    for (name, mana_cost, text) in [
        (
            "Silence",
            "{W}",
            "Your opponents can't cast spells this turn.",
        ),
        (
            "Turf Wound",
            "{2}{R}",
            "Target player can't play lands this turn.\nDraw a card.",
        ),
        (
            "Cease-Fire",
            "{2}{W}",
            "Target player can't cast creature spells this turn.\nDraw a card.",
        ),
    ] {
        let (path, error, contributions) = compile(name, "Instant", mana_cost, text);
        assert_eq!(path, CompilePath::Node, "{name}: {error}");
        assert!(
            matches!(
                contributions.as_slice(),
                [PlayerRuleContribution::Restriction(_)]
            ),
            "{name}: {error} {contributions:?}"
        );
    }
}

#[test]
fn two_prohibitions_of_one_effect_stay_two_rules() {
    let (_, error, contributions) = compile(
        "Abeyance",
        "Instant",
        "{1}{W}",
        "Until end of turn, target player can't cast instant or sorcery spells, and that player can't activate abilities that aren't mana abilities.\nDraw a card.",
    );
    assert_eq!(contributions.len(), 2, "{error}");
}

#[test]
fn a_search_prohibition_of_a_turn_is_one_rule() {
    let (_, error, contributions) = compile(
        "Shadow of Doubt",
        "Instant",
        "{U/B}{U/B}",
        "Players can't search libraries this turn.\nDraw a card.",
    );
    assert!(
        matches!(
            contributions.as_slice(),
            [PlayerRuleContribution::Restriction(_)]
        ),
        "{error} {contributions:?}"
    );
}

#[test]
fn resolving_land_plays_and_player_hexproof_lower() {
    for (name, type_line, mana_cost, text) in [
        (
            "Explore",
            "Sorcery",
            "{1}{G}",
            "You may play an additional land this turn.\nDraw a card.",
        ),
        (
            "Summer Bloom",
            "Sorcery",
            "{1}{G}",
            "You may play up to three additional lands this turn.",
        ),
    ] {
        let (_, error, contributions) = compile(name, type_line, mana_cost, text);
        assert!(
            matches!(
                contributions.as_slice(),
                [PlayerRuleContribution::LandPlays(_)]
            ),
            "{name}: {error} {contributions:?}"
        );
    }
    let (_, error, contributions) = compile(
        "Blossoming Calm",
        "Instant",
        "{W}",
        "You gain hexproof until your next turn. You gain 2 life.",
    );
    assert!(
        matches!(
            contributions.as_slice(),
            [PlayerRuleContribution::Restriction(_)]
        ),
        "{error} {contributions:?}"
    );
}

#[test]
fn a_resolution_gives_a_player_shroud() {
    let (_, error, contributions) = compile(
        "Gilded Light",
        "Instant",
        "{1}{W}",
        "You gain shroud until end of turn.\nCycling {2}",
    );
    assert!(
        matches!(
            contributions.as_slice(),
            [PlayerRuleContribution::Restriction(_)]
        ),
        "{error} {contributions:?}"
    );
}
