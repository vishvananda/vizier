//! Accepted readings and near misses of face-down entries, static and entry
//! abilities.
use super::{CompilePath, tests::probe_source};

fn compiles(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|refusal| format!("{refusal:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

#[test]
fn a_player_manifests_the_top_card_of_another_library() {
    let text = "At the beginning of each opponent's upkeep, you manifest the top card \
                of that player's library. (Put it onto the battlefield face down as a \
                2/2 creature. Turn it face up any time for its mana cost if it's a \
                creature card.)";
    compiles("Creature — Ape", text).unwrap();
}

fn face_down_entry_inputs(card: &crate::CompiledCard) -> Option<usize> {
    fn find(operations: &[vizier_rules::Operation]) -> Option<usize> {
        operations.iter().find_map(|operation| {
            if let vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ManifestCards,
                inputs,
                ..
            } = operation
            {
                return Some(inputs.len());
            }
            vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .find_map(find)
        })
    }
    card.abilities
        .iter()
        .find_map(|ability| find(&ability.program.operations))
}

#[test]
fn a_returned_card_is_a_face_down_forest_under_its_owners_control() {
    let text = "Whenever another nontoken creature you control dies, you may return it to \
                the battlefield face down under its owner's control. It's a Forest land. \
                (It has no other types or abilities.)";
    let card = compiles("Legendary Creature — Treefolk", text).unwrap();
    assert_eq!(face_down_entry_inputs(&card), Some(5));
}

#[test]
fn hand_cards_enter_face_down_as_five_five_artifact_creatures() {
    let text = "−7: Put any number of cards from your hand onto the battlefield face down. \
                They're 5/5 artifact creatures.";
    compiles("Legendary Planeswalker — Tezzeret", text).unwrap();
    let other = "Put any number of cards from your hand onto the battlefield face down. \
                 They're 4/4 artifact creatures.";
    assert!(compiles("Sorcery", other).is_err());
}

#[test]
fn an_opponent_of_your_choice_is_asked_as_the_permanent_enters() {
    let text = "This enchantment enters under the control of an opponent of your choice.";
    let card = compiles("Enchantment", text).unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability
            .program
            .operations
            .contains(&vizier_rules::Operation::ConstEntryValueDomain {
                out: vizier_rules::Register::new(0, vizier_rules::ValueType::EntryValueDomain),
                value: crate::EntryValueKind::ControllingOpponent,
            })
    }));
    let text = "This creature enters under the control of a player of your choice.";
    assert!(compiles("Creature — Human", text).is_err());
}

#[test]
fn a_creature_cannot_attack_its_owner_or_their_planeswalkers() {
    let text = "This creature can't attack its owner or planeswalkers its owner controls.";
    compiles("Creature — Phyrexian Minion", text).unwrap();
    let text = "Enchanted creature can't attack its owner or planeswalkers its owner controls.";
    assert!(compiles("Enchantment — Aura", text).is_err());
}

#[test]
fn odd_or_even_is_chosen_as_the_permanent_enters_and_read_as_a_mana_value() {
    let text = "As this creature enters, choose odd or even. (Zero is even.)\n\
                This creature has protection from each mana value of the chosen quality.";
    compiles("Creature — Human Soldier", text).unwrap();
    let text = "This creature has protection from each mana value of the chosen quality.";
    assert!(compiles("Creature — Human Soldier", text).is_err());
}

#[test]
fn a_creature_chosen_as_the_permanent_enters_is_the_chosen_creature_of_its_ability() {
    let text = "As this creature enters, choose another creature you control.\n\
                Sacrifice this creature: The chosen creature gains indestructible until end of turn.";
    compiles("Creature — Human Soldier", text).unwrap();
}

#[test]
fn the_chosen_creature_takes_a_static_change_and_is_sacrificed() {
    let text = "As this creature enters, choose another creature you control.\n\
                The chosen creature gets +3/+3 and has flying.\n\
                When this creature leaves the battlefield, sacrifice the chosen creature.";
    compiles("Creature — Demon", text).unwrap();
}
