//! Cards outside the game (rules 400.11 and 701.48): one choice of one card
//! that the chooser owns there.

use vizier_rules::{ActionKind, ObjectPredicate, Operation};

use super::CompilePath;
use super::tests::{audit, probe_source};
use crate::gather::Gather as _;

/// The card, if each of its abilities lowers, after the artifact admits it.
fn compiled(type_line: &str, text: &str) -> crate::CompiledCard {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source = probe_source(type_line, text);
    source.mana_cost = Some("{1}{B}".to_owned());
    if type_line.starts_with("Creature") {
        source.power = Some("2".into());
        source.toughness = Some("2".into());
    }
    let (path, result) = grammar.compile_with_path(&source, &rules);
    let card = result.unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

/// The outside choices of the card's programs: the predicate, whether cards
/// of exile are offered too, whether the card goes to the library and whether
/// it is shown.
fn choices(card: &crate::CompiledCard) -> Vec<(ObjectPredicate, bool, bool, bool)> {
    fn find(operations: &[Operation], found: &mut Vec<(ObjectPredicate, bool, bool, bool)>) {
        for operation in operations {
            if let Operation::ChooseOutsideCard {
                predicate,
                also,
                top_of_library,
                reveal,
                ..
            } = operation
            {
                found.push((predicate.clone(), also.is_some(), *top_of_library, *reveal));
            } else if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                find(then_operations, found);
                find(else_operations, found);
            }
        }
    }
    let mut found = Vec::new();
    for ability in &card.abilities {
        find(&ability.program.operations, &mut found);
    }
    found
}

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn a_wish_offers_the_cards_of_its_filter() {
    for text in [
        "You may reveal a sorcery card you own from outside the game and put it into your hand. Exile Node Probe.",
        "You may reveal a noncreature card you own from outside the game and put it into your hand.",
        "You may reveal an Eldrazi card you own from outside the game and put it into your hand.",
    ] {
        let found = choices(&compiled("Sorcery", text));
        assert_eq!(found.len(), 1, "{text}");
        let (predicate, exile, library, reveal) = &found[0];
        assert_ne!(*predicate, ObjectPredicate::All(Vec::new()), "{text}");
        assert!(!exile && !library && *reveal, "{text}");
    }
}

/// A card of any quality is not shown (rule 400.11b).
#[test]
fn a_card_of_any_quality_stays_private() {
    let text = "You may put a card you own from outside the game into your hand.";
    let found = choices(&compiled("Sorcery", text));
    assert_eq!(
        found,
        [(ObjectPredicate::All(Vec::new()), false, false, false)],
        "{text}"
    );
}

#[test]
fn face_up_cards_of_exile_join_the_pool() {
    let text = "You may reveal an artifact card you own from outside the game or choose a face-up artifact card you own in exile. Put that card into your hand.";
    let found = choices(&compiled("Sorcery", text));
    assert_eq!(found.len(), 1);
    assert!(found[0].1 && found[0].3, "{found:?}");
}

/// Learn takes its Lesson with the same choice (rule 701.48a).
#[test]
fn learn_takes_a_lesson_with_the_same_choice() {
    let found = choices(&compiled("Sorcery", "Learn."));
    assert_eq!(found, [(ObjectPredicate::Subtype(0), false, false, true)]);
}

/// Several cards are several choices, and a shuffle or a cast is another use
/// of the chosen card. None of them lowers to this choice.
#[test]
fn other_uses_of_outside_cards_refuse() {
    for text in [
        "Shuffle up to four cards you own from outside the game into your library.",
        "Cast any number of Eldrazi spells from among cards you own outside the game without paying their mana costs.",
    ] {
        assert_ne!(refusals("Sorcery", text), Vec::<String>::new(), "{text}");
    }
}

/// The actions of one kind in the card's programs, at any depth.
fn actions(card: &crate::CompiledCard, wanted: ActionKind) -> usize {
    fn count(operation: &Operation, wanted: ActionKind) -> usize {
        usize::from(matches!(
            operation,
            Operation::ApplyAction { kind, .. } if *kind == wanted
        )) + vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .flatten()
            .map(|inner| count(inner, wanted))
            .sum::<usize>()
    }
    card.abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .map(|operation| count(operation, wanted))
        .sum()
}

/// One action moves the cards and attaches them (rule 303.4i).
#[test]
fn cards_enter_attached_to_the_source() {
    for text in [
        "When this creature enters, you may put an Aura card from your hand onto the battlefield attached to this creature.",
        "When this creature enters, return target Equipment card from your graveyard to the battlefield attached to this creature.",
    ] {
        let card = compiled("Creature — Human", text);
        assert_eq!(actions(&card, ActionKind::AttachedEntry), 1, "{text}");
    }
}

/// The player chooses the host as the card enters (rule 303.4f), so the card
/// is not attached to the source.
#[test]
fn a_card_enters_attached_to_a_chosen_host() {
    let text = "Return target Aura card from your graveyard to the battlefield attached to a \
                creature you control.";
    let card = compiled("Sorcery", text);
    assert_eq!(
        actions(&card, ActionKind::AttachedEntryAmongSet),
        1,
        "{text}"
    );
}

/// A conditional move in the last instruction runs where its branch runs
/// (rule 608.2n). An instruction after it keeps the refusal.
#[test]
fn a_spell_moves_itself_by_its_last_branch() {
    let text = "You gain 4 life. Then if an opponent has more life than you, return Node Probe to its owner's hand.";
    let card = compiled("Sorcery", text);
    assert_eq!(actions(&card, ActionKind::MoveResolvingSpell), 1, "{text}");
    let text = "If an opponent has more life than you, return Node Probe to its owner's hand. You gain 4 life.";
    assert!(!refusals("Sorcery", text).is_empty(), "{text}");
}

/// Entry state that a filter decides reads each card as it would enter (rule
/// 614.12), and one action moves the set.
#[test]
fn a_filtered_entry_state_moves_the_set_once() {
    let text = "Return target creature card from your graveyard to the battlefield. If a Hero enters this way, it enters with two additional +1/+1 counters on it.";
    let card = compiled("Sorcery", text);
    assert_eq!(actions(&card, ActionKind::ConditionalEntry), 1, "{text}");
}
