//! The general token copy: each admitted operand form and its near miss. A
//! copy of an Aura takes its host as it enters (rule 303.4f), so no form
//! needs a proof that its object is not one.

use vizier_content_magic::token_copy_program::CopyChange;
use vizier_rules::{Operation, ProposalKind};

use super::NodeAbility;
use super::tests::audit;

/// The copy proposal's input count and the sole definition's exceptions.
fn copy(type_line: &str, text: &str) -> (usize, Vec<CopyChange>) {
    let audits = audit(type_line, text);
    assert!(
        !audits.is_empty()
            && audits
                .iter()
                .all(|ability| ability.lowered.is_some() && ability.refusals.is_empty()),
        "{text}: {audits:?}"
    );
    let body = match &audits[0].lowered {
        Some(NodeAbility::Triggered(node)) => &node.body,
        Some(NodeAbility::Spell(body)) => body,
        _ => panic!("{text}: {audits:?}"),
    };
    let inputs = body
        .program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                inputs,
            } = operation
            {
                Some(inputs.len())
            } else if let Operation::ForEach { operations, .. } = operation {
                operations.iter().find_map(|inner| {
                    if let Operation::ProposeEvent {
                        kind: ProposalKind::CreateTokenCopy,
                        inputs,
                    } = inner
                    {
                        Some(inputs.len())
                    } else {
                        None
                    }
                })
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("{text}: no copy proposal"));
    (inputs, body.tokens[0].copy_changes.clone())
}

#[test]
fn count_player_and_entry_use_the_object_form() {
    for (text, inputs) in [
        ("Create a token that's a copy of target creature.", 3),
        ("Create two tokens that are copies of target creature.", 4),
        (
            "Create two tapped tokens that are copies of target creature.",
            5,
        ),
        (
            "Target opponent creates a token that's a copy of target creature.",
            4,
        ),
    ] {
        assert_eq!(copy("Sorcery", text), (inputs, Vec::new()), "{text}");
    }
    // A permanent can be an Aura, whose token takes a host (rule 303.4f).
    assert_eq!(
        copy(
            "Sorcery",
            "Create two tokens that are copies of target permanent."
        ),
        (4, Vec::new())
    );
    assert_eq!(
        copy(
            "Sorcery",
            "Each player creates a token that's a copy of target permanent."
        ),
        (4, Vec::new())
    );
}

#[test]
fn exceptions_are_one_list_of_changes() {
    for (text, changes) in [
        (
            "Create a token that's a copy of target creature, except it isn't legendary.",
            vec![CopyChange::RemoveSupertypes],
        ),
        (
            "Create a token that's a copy of target creature, except it's an artifact in addition to its other types.",
            vec![CopyChange::AddCardTypes],
        ),
        (
            "Create a token that's a copy of target creature, except it has haste.",
            vec![CopyChange::AddAbilities],
        ),
        (
            "Create a token that's a copy of target creature, except it's 1/1 and has haste.",
            vec![CopyChange::SetPowerToughness, CopyChange::AddAbilities],
        ),
    ] {
        assert_eq!(copy("Sorcery", text), (4, changes), "{text}");
    }
}

#[test]
fn a_dead_creature_is_read_as_it_last_existed() {
    let (inputs, _) = copy(
        "Enchantment",
        "Whenever a creature you control dies, create a token that's a copy of that creature.",
    );
    assert_eq!(inputs, 4);
    // A dead permanent that was an Aura takes a new host (rule 303.4f).
    assert_eq!(
        copy(
            "Enchantment",
            "Whenever a permanent you control is put into a graveyard from the battlefield, create a token that's a copy of that permanent.",
        ),
        (4, Vec::new())
    );
}

#[test]
fn an_entering_permanent_of_any_type_is_copied() {
    let (inputs, _) = copy(
        "Enchantment",
        "Whenever a nontoken creature you control enters, create a token that's a copy of that creature.",
    );
    assert_eq!(inputs, 4);
    assert_eq!(
        copy(
            "Enchantment",
            "Whenever a nontoken enchantment you control enters, create a token that's a copy of that enchantment.",
        ),
        (4, Vec::new())
    );
}

#[test]
fn the_source_of_any_type_is_copied() {
    let (inputs, changes) = copy(
        "Legendary Artifact",
        "At the beginning of your upkeep, create a token that's a copy of this artifact, except it isn't legendary.",
    );
    assert_eq!((inputs, changes), (4, vec![CopyChange::RemoveSupertypes]));
    assert_eq!(
        copy(
            "Enchantment",
            "At the beginning of your upkeep, create a token that's a copy of this enchantment.",
        ),
        (4, Vec::new())
    );
}

/// The card of a move or of a cost can stand in a target register. The copy
/// reads its object (rule 608.2h).
#[test]
fn a_card_that_the_resolution_or_its_cost_moved_is_copied() {
    for (type_line, text) in [
        (
            "Artifact",
            "At the beginning of combat on your turn, draw a card. Then you may exile an artifact or creature card from your hand. If you do, create a token that's a copy of the exiled card, except it's a 3/3 Golem artifact creature in addition to its other types.",
        ),
        (
            "Creature — Zombie",
            "{3}, {T}, Sacrifice another Zombie: Create two tokens that are copies of the sacrificed creature.",
        ),
        (
            "Enchantment",
            "Whenever another nontoken creature you control dies, you may exile it. If you do, create a token that's a copy of that card, except it's an enchantment and loses all other card types.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000c102", "name": "Copy of a Moved Card",
            "layout": "normal", "type_line": type_line, "mana_cost": "{0}", "oracle_text": text,
            "power": "1", "toughness": "1", "keywords": []
        });
        let base = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &base);
        assert!(compiled.is_ok(), "{text}: {compiled:?}");
    }
}
