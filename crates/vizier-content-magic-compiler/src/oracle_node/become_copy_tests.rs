//! A copy effect is one `BecomeCopy` action: the affected permanents, the
//! copied object, the duration, whether the resolving ability is kept and,
//! with other exceptions, one definition (CR 613.2a, 707.2, 707.9).
use crate::gather::Gather as _;
use vizier_rules::{ActionKind, Operation, Register};

use crate::oracle_node::CompilePath;

/// The operands of every copy action of the compiled card, or `None` when
/// the card is refused. Each entry carries the retained-ability constant.
fn copies(type_line: &str, text: &str) -> Option<Vec<(usize, bool)>> {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c0b1",
        "name": "Copy Witness",
        "layout": "normal",
        "mana_cost": (!type_line.contains("Land")).then_some("{2}"),
        "type_line": type_line,
        "oracle_text": text,
        "power": type_line.contains("Creature").then_some("1"),
        "toughness": type_line.contains("Creature").then_some("1"),
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    let card = card.ok()?;
    assert_eq!(path, CompilePath::Node);
    let found = card
        .abilities
        .iter()
        .flat_map(|ability| {
            let operations = &ability.program.operations;
            operations.iter().filter_map(move |operation| {
                let Operation::ApplyAction {
                    kind: ActionKind::BecomeCopy,
                    inputs,
                    ..
                } = operation
                else {
                    return None;
                };
                Some((inputs.len(), constant_bool(operations, *inputs.get(3)?)?))
            })
        })
        .gather();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Some(found)
}

fn constant_bool(operations: &[Operation], register: Register) -> Option<bool> {
    operations.iter().find_map(|operation| {
        let Operation::ConstBool { out, value } = operation else {
            return None;
        };
        (*out == register).then_some(*value)
    })
}

#[test]
fn a_target_is_copied_until_end_of_turn() {
    let found = copies(
        "Artifact",
        "{2}: This artifact becomes a copy of target artifact, creature, enchantment, or land until end of turn.",
    );
    assert_eq!(found, Some(vec![(4, false)]));
}

#[test]
fn the_resolving_ability_is_kept_as_a_typed_operand() {
    let found = copies(
        "Land",
        "{2}, {T}: This land becomes a copy of target land, except it has this ability.",
    );
    assert_eq!(found, Some(vec![(4, true)]));
}

#[test]
fn listed_exceptions_travel_in_one_definition() {
    let found = copies(
        "Land",
        "{4}{U}: This land becomes a copy of target creature you control until end of turn, except it isn't legendary and it's a Robot artifact in addition to its other types.",
    );
    assert_eq!(found, Some(vec![(5, false)]));
}

#[test]
fn another_target_can_be_the_recipient() {
    let found = copies(
        "Instant",
        "Target artifact or creature becomes a copy of another target artifact or creature.",
    );
    assert_eq!(found, Some(vec![(4, false)]));
}

#[test]
fn a_color_exception_without_a_copy_change_is_refused() {
    let found = copies(
        "Creature — Shapeshifter",
        "{2}: This creature becomes a copy of target creature, except it doesn't copy that creature's color.",
    );
    assert_eq!(found, None);
}

#[test]
fn an_interval_that_a_condition_ends_is_refused() {
    let found = copies(
        "Artifact",
        "{2}: This artifact becomes a copy of target creature for as long as this artifact remains tapped.",
    );
    assert_eq!(found, None);
}

#[test]
fn a_delayed_body_has_no_current_ability_to_keep() {
    let found = copies(
        "Creature — Shapeshifter",
        "{2}: At the beginning of the next end step, this creature becomes a copy of target creature, except it has this ability.",
    );
    assert_eq!(found, None);
}
