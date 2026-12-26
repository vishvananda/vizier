//! Triggers whose conditions and bodies read the object of their event.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn an_intervening_condition_reads_a_number_of_the_entering_creature() {
    assert_eq!(
        refusals(
            "Creature — Human",
            "Whenever another creature you control enters, if it has greater power than this \
             creature, put a +1/+1 counter on this creature.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn another_spell_of_an_own_cast_is_another_than_the_source() {
    assert_eq!(
        refusals(
            "Creature — Human",
            "When you cast this spell, if you've cast another spell this turn, copy this spell.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_condition_reads_the_defending_player_of_the_event_object() {
    assert_eq!(
        refusals(
            "Creature — Ogre",
            "Whenever a creature an opponent controls attacks, if you're the defending player, \
             create a 3/3 red Ogre creature token unless that creature's controller pays {3}.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_permanent_reveals_the_first_draw_for_its_linked_ability() {
    assert_eq!(
        refusals(
            "Enchantment",
            "Reveal the first card you draw each turn. Whenever you reveal a basic land card \
             this way, draw a card.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_permanent_offers_the_reveal_of_the_first_draw() {
    assert_eq!(
        refusals(
            "Creature — Human",
            "You may reveal the first card you draw each turn as you draw it. Whenever you \
             reveal an instant or sorcery card this way, create a 1/1 white Soldier creature \
             token.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_delayed_return_of_the_event_card_stands_beside_another_effect() {
    assert_eq!(
        refusals(
            "Creature — Gargoyle",
            "When this creature dies, return it to the battlefield under its owner's control at \
             the beginning of the next end step and you skip your next draw step.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_reflexive_ability_reads_the_amount_of_its_creator_event() {
    assert_eq!(
        refusals(
            "Creature — Human",
            "Whenever you gain life, you may pay {G}. When you do, target creature gets +X/+X \
             until end of turn, where X is the amount of life you gained.",
        ),
        Vec::<String>::new()
    );
}
