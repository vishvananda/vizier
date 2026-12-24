//! Entry state is part of the battlefield entry: counters, the tapped status
//! and an attachment (rules 303.4i, 614.1c and 614.12).
use crate::oracle_node::CompilePath;
use vizier_rules::{ActionKind, Operation};

fn source(mana_cost: &str, type_line: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000be11",
        "name": "Entry State Witness", "layout": "normal",
        "mana_cost": mana_cost, "type_line": type_line, "oracle_text": text,
        "power": "1", "toughness": "1"
    }))
    .unwrap()
}

/// The operand count of each action of the kind, in every block.
fn operands(operations: &[Operation], wanted: ActionKind, found: &mut Vec<usize>) {
    for operation in operations {
        if let Operation::ApplyAction { kind, inputs, .. } = operation
            && *kind == wanted
        {
            found.push(inputs.len());
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. } = operation
        {
            operands(operations, wanted, found);
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            operands(then_operations, wanted, found);
            operands(else_operations, wanted, found);
        }
    }
}

/// Compile one card, check its catalog, and give the operand counts.
fn lowered(mana_cost: &str, type_line: &str, text: &str, wanted: ActionKind) -> Vec<usize> {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(mana_cost, type_line, text);
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&card)
    );
    let card = result.unwrap();
    let mut found = Vec::new();
    for ability in &card.abilities {
        operands(&ability.program.operations, wanted, &mut found);
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    found
}

fn refused(mana_cost: &str, type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = source(mana_cost, type_line, text);
    let (_, result) = compiler.compile_with_path(&card, &rules);
    assert!(result.is_err(), "{text}");
}

#[test]
fn a_tapped_countered_return_adds_the_tapped_operand() {
    let relocation = ActionKind::CounteredObjectRelocation;
    for (mana_cost, type_line, text) in [
        (
            "{B}",
            "Artifact Creature — Zombie",
            "{3}{B}: Return this card from your graveyard to the battlefield tapped with two +1/+1 counters on it.",
        ),
        (
            "{2}{B}",
            "Creature — Zombie",
            "{8}: Return this card from your graveyard to the battlefield tapped with a finality counter on it.",
        ),
        (
            "{B}",
            "Instant",
            "Until end of turn, target creature gains \"When this creature dies, return it to the battlefield tapped under its owner's control with a +1/+1 counter on it.\"",
        ),
    ] {
        assert_eq!(
            lowered(mana_cost, type_line, text, relocation),
            [11],
            "{text}"
        );
    }
}

#[test]
fn a_countered_set_is_one_action() {
    let relocation = ActionKind::CounteredObjectRelocation;
    for (mana_cost, type_line, text) in [
        (
            "{1}{U}",
            "Instant",
            "Exile target artifact or creature, then return that card to the battlefield under its owner's control with a +1/+1 counter on it.",
        ),
        (
            "{1}{W}",
            "Instant — Arcane",
            "Exile target creature. At the beginning of the next end step, return that card to the battlefield under its owner's control with a +1/+1 counter on it.",
        ),
        (
            "{4}{B}{B}",
            "Sorcery",
            "Put one, two, or three target creature cards from graveyards onto the battlefield under your control. Each of them enters with an additional -1/-1 counter on it.",
        ),
    ] {
        assert_eq!(
            lowered(mana_cost, type_line, text, relocation),
            [5],
            "{text}"
        );
    }
}

#[test]
fn an_aura_card_returns_from_its_graveyard_attached() {
    for text in [
        "Enchant creature\nEnchanted creature gets +1/+0 and has flying.\n{3}{W}: Return this card from your graveyard to the battlefield attached to target creature. Activate only as a sorcery.",
        "Enchant creature\nEnchanted creature gets +1/+1 and has trample.\nWhen a creature with mana value 6 or greater enters, you may return this card from your graveyard to the battlefield attached to that creature.",
    ] {
        assert_eq!(
            lowered("{W}", "Enchantment — Aura", text, ActionKind::AuraReturn),
            [2],
            "{text}"
        );
    }
}

#[test]
fn entry_states_without_an_operand_are_refused() {
    // Only an Aura returns attached this way.
    refused(
        "{1}",
        "Artifact — Equipment",
        "{3}: Return this card from your graveyard to the battlefield attached to target creature.\nEquip {1}",
    );
    // Two counter kinds on one entry.
    refused(
        "{2}{B}",
        "Sorcery",
        "Return target permanent card from your graveyard to the battlefield with a hexproof counter and an indestructible counter on it.",
    );
}

/// Rule 614.12: the entry tests the card that enters.
#[test]
fn a_return_states_a_counter_for_a_creature_that_enters() {
    let text = "Return target artifact or creature card with mana value 3 or less from your graveyard to the battlefield. If a creature enters this way, it enters with an additional +1/+1 counter on it.";
    lowered(
        "{2}{B}",
        "Sorcery",
        text,
        ActionKind::CounteredObjectRelocation,
    );
}

#[test]
fn face_down_and_unsupported_counter_entries_are_refused() {
    for text in [
        "{8}: Return this card from your graveyard to the battlefield tapped with a decayed counter on it.",
        "When this creature dies, return it to the battlefield face down under your control.",
    ] {
        refused("{2}{B}", "Creature — Zombie", text);
    }
}
