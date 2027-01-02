//! Which values of its event a trigger can read together, and the near misses
//! that stay refused.
use super::CompilePath;
use crate::{TriggerCapture, TriggerEventKind};
use vizier_content_magic::{EventRole, event_parameter};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// The card and its catalog, which the validation takes.
pub(super) fn catalogued(
    type_line: &str,
    text: &str,
) -> (crate::CompiledCard, vizier_content_magic::DefinitionCatalog) {
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    (card, catalog)
}

pub(super) fn admitted(type_line: &str, text: &str) -> crate::CompiledCard {
    catalogued(type_line, text).0
}

pub(super) fn refused(text: &str, gap: &str) {
    refused_as("Enchantment", text, gap);
}

pub(super) fn refused_as(type_line: &str, text: &str, gap: &str) {
    let error = compile(type_line, text).expect_err(text);
    assert!(error.contains(gap), "{text}: {error}");
}

pub(super) fn triggers(card: &crate::CompiledCard) -> Vec<&crate::TriggerSpec> {
    card.abilities
        .iter()
        .filter_map(|ability| ability.spec.trigger.as_ref())
        .collect()
}

/// Rule 702.165a: the creature gets every ability, and one with two events is
/// one definition for each of them.
#[test]
fn backup_can_give_a_trigger_with_two_events() {
    let card = admitted(
        "Creature",
        "Backup 1\nTrample\nWhenever this creature deals combat damage to a player or battle, \
         draw a card.",
    );
    let watches = triggers(&card)
        .into_iter()
        .filter(|trigger| trigger.event != TriggerEventKind::ZoneChange)
        .count();
    assert_eq!(watches, 2);
}

/// Rule 603.4: "that player" in the condition is the damaged player.
#[test]
fn a_damage_watch_can_ask_about_the_damaged_player() {
    for text in [
        "Whenever a creature deals combat damage to a player, if that player controls a Swamp, \
         draw a card.",
        "Whenever one or more creatures you control deal combat damage to a player, if that \
         player has 10 or less life, they lose 1 life.",
    ] {
        let card = admitted("Enchantment", text);
        assert!(
            triggers(&card)
                .iter()
                .all(|trigger| trigger.event == TriggerEventKind::Damage)
        );
    }
    refused(
        "Whenever a creature deals combat damage to a player, if that creature has flying, \
         draw a card.",
        "object of this observed event in a condition",
    );
}

/// Rule 601.2h: the number of the payment does not take the place of the
/// spell that it paid for.
#[test]
fn a_cast_trigger_can_read_the_spell_beside_its_payment() {
    let text = "Whenever you cast a creature spell, that creature enters with X additional +1/+1 \
                counters on it, where X is the amount of mana spent to cast it.";
    let (card, catalog) = catalogued("Enchantment", text);
    let stored = catalog
        .abilities
        .iter()
        .find_map(|ability| ability.trigger.as_ref())
        .expect("one trigger");
    assert_eq!(stored.captures, [TriggerCapture::SpellManaSpent]);
    let body = &card.abilities[0].program;
    let spell = event_parameter(body, EventRole::Object).expect("the spell");
    let paid = event_parameter(body, EventRole::Amount).expect("the payment");
    assert_ne!(spell, paid);
    // The event keeps no caster beside the payment.
    refused(
        "Whenever a player casts a spell, that player loses life equal to the amount of mana \
         spent to cast that spell.",
        "event player",
    );
}

/// Rule 605.1b: a trigger on a tap for mana is a mana ability only when it
/// could add mana, and only then its choice has no time.
#[test]
fn a_trigger_on_mana_can_offer_a_choice_when_it_adds_none() {
    admitted(
        "Enchantment",
        "Whenever an opponent taps a Mountain for mana, you may gain 1 life.",
    );
    refused(
        "Whenever a player taps a Mountain for mana, that player may add {R}.",
        "decision in a triggered mana ability",
    );
}
