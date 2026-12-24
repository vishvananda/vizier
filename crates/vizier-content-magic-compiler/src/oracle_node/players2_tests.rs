//! Which player a text names, at each observer that knows that player.

use crate::oracle_node::{CompilePath, tests::probe_source};
use vizier_content_magic::TriggerEventKind;

/// The one trigger of the card, which must also pass the catalog.
fn lowered(type_line: &str, text: &str) -> crate::CompiledCard {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(&source)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

fn refused(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (_, result) = compiler.compile_with_path(&source, &rules);
    assert!(result.is_err(), "{text}");
}

#[test]
fn each_observer_supplies_that_player() {
    for (type_line, text, event) in [
        (
            "Creature — Beast",
            "Whenever a player casts a spell, if it's not their turn, that player draws a card.",
            TriggerEventKind::SpellCast,
        ),
        (
            "Enchantment",
            "Whenever a player casts a spell, counter it unless that player pays {3}.",
            TriggerEventKind::SpellCast,
        ),
        (
            "Creature — Human",
            "Whenever an opponent sacrifices an artifact, this creature deals 2 damage to them.",
            TriggerEventKind::ZoneChange,
        ),
        (
            "Creature — Cleric",
            "Whenever you lose life during your turn, draw a card.",
            TriggerEventKind::LifeChange,
        ),
    ] {
        let card = lowered(type_line, text);
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, event, "{text}");
    }
}

/// Rule 109.5: "that player" after damage to you is the controller of the
/// source. The watch stores that player, never the damaged one.
#[test]
fn a_damage_source_controller_is_not_the_damaged_player() {
    let card = lowered(
        "Enchantment",
        "Whenever a source an opponent controls deals damage to you, that player sacrifices a permanent.",
    );
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::Damage);
    assert!(
        matches!(
            trigger.subject,
            crate::TriggerSubject::MatchingDamage(watch) if watch.names_dealer_controller()
        ),
        "{trigger:?}"
    );
    // A watch that also reads permanents has no one player to store.
    refused(
        "Enchantment",
        "Whenever a source an opponent controls deals damage to you or a permanent you control, that player sacrifices a permanent.",
    );
}

#[test]
fn cards_of_opponents_take_the_owner_test() {
    let card = lowered(
        "Enchantment",
        "Whenever a black card is put into an opponent's graveyard from anywhere, you may draw a card.",
    );
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::ZoneChange);
    lowered(
        "Creature — Zombie",
        "This creature gets +1/+1 for each creature card in your opponents' graveyards.",
    );
}

/// The payment names the controller of the cast spell, so the trigger keeps
/// its spell and captures no player.
#[test]
fn a_caster_counter_payment_keeps_the_spell() {
    for who in ["a player", "an opponent"] {
        let text =
            format!("Whenever {who} casts a spell, counter it unless that player pays {{3}}.");
        let card = lowered("Enchantment", &text);
        let rules = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let ability = &catalog.abilities[0];
        let payment = ability.resolution_payment.as_ref().unwrap();
        assert_eq!(
            (payment.payer, payment.effect_on),
            (
                vizier_content_magic::TriggerPlayer::SubjectController,
                vizier_content_magic::ResolutionPaymentOutcome::Declined
            ),
            "{text}"
        );
        assert!(
            ability.trigger.as_ref().unwrap().captures.is_empty(),
            "{text}"
        );
    }
}

#[test]
fn a_set_adds_each_hand_but_no_library() {
    lowered(
        "Creature — Demon",
        "This creature gets -1/-1 for each card in your opponents' hands.",
    );
    // The grammar has no reading for a library count over a set of players.
    refused(
        "Artifact",
        "{T}: You gain life equal to the number of cards in your opponents' libraries.",
    );
}

#[test]
fn a_damage_part_can_name_a_set() {
    lowered(
        "Creature — Lizard",
        "When this creature enters, it deals 1 damage to each opponent and 1 damage to each creature your opponents control.",
    );
}

#[test]
fn a_group_of_target_players_is_visited() {
    for text in [
        "Two target players each draw a card.",
        "Any number of target players each gain 6 life.",
        "Any number of target players each gain life equal to the greatest mana value among permanents you control.",
    ] {
        lowered("Sorcery", text);
    }
}

/// A group binds no parameter, so one target after it has none to bind.
#[test]
fn one_target_after_a_player_group_refuses() {
    refused(
        "Sorcery",
        "Any number of target players each draw a card. Destroy target creature.",
    );
}

#[test]
fn a_total_of_life_lost_adds_each_player_of_the_set() {
    lowered(
        "Creature — Horror",
        "This creature enters with X +1/+1 counters on it, where X is the total life lost by your opponents this turn.",
    );
    lowered(
        "Artifact",
        "{T}, Sacrifice this artifact: You gain life equal to the total life lost by all players this turn.",
    );
}

#[test]
fn an_act_of_a_player_can_have_an_event_condition() {
    lowered(
        "Creature — Human Artificer",
        "Whenever you get one or more {E} during your turn, creatures you control get +1/+1 until end of turn.",
    );
}

#[test]
fn each_player_of_a_life_loss_reads_its_own_history() {
    lowered(
        "Enchantment",
        "At the beginning of each end step, each opponent loses life equal to the life they lost this turn.",
    );
}

#[test]
fn an_expend_trigger_watches_the_mana_spent_on_spells() {
    lowered(
        "Creature — Raccoon Warrior",
        "Whenever you expend 4, this creature deals 2 damage to each opponent.",
    );
}

#[test]
fn an_entry_can_name_the_zone_it_came_from() {
    lowered(
        "Creature — Beast",
        "Whenever this creature or another permanent enters from a graveyard, draw a card.",
    );
    lowered(
        "Legendary Creature — Human Druid",
        "Whenever you cast a spell from exile or a land you control enters from exile, create a 2/2 green Wolf creature token.",
    );
}

#[test]
fn a_die_roll_is_an_act_of_its_player() {
    lowered(
        "Creature — Dwarf Shaman",
        "Whenever you roll one or more dice, this creature deals 1 damage to each opponent.",
    );
}

#[test]
fn a_count_that_names_the_actor_is_read_for_each_player() {
    lowered(
        "Enchantment",
        "Whenever you attack, each opponent loses life equal to the number of creatures attacking them.",
    );
}

#[test]
fn several_players_discard_at_random() {
    lowered(
        "Sorcery",
        "Each player draws three cards, then discards three cards at random.",
    );
    lowered("Sorcery", "Each opponent discards two cards at random.");
}
