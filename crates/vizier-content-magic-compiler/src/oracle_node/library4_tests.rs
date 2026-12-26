//! Looks and reveals that hold the seen cards, on printed wordings.

use super::tests::{audit, probe_source};
use crate::gather::Gather as _;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

fn lowers(cases: &[(&str, &str)]) {
    for (type_line, text) in cases {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

fn refuses(cases: &[(&str, &str)]) {
    for (type_line, text) in cases {
        assert_ne!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

/// A look or a reveal after an effect reads what the effect left, so the
/// instruction cursor runs the program (CR 608.2c).
#[test]
fn a_look_after_an_effect_lowers_for_the_instruction_cursor() {
    let text = "Draw two cards, then look at the top card of each player's library.";
    lowers(&[("Instant", text)]);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = compiler
        .compile(&probe_source("Instant", text), &rules)
        .unwrap();
    assert!(
        card.abilities
            .iter()
            .any(|ability| vizier_rules::choice_prefix::looks_after_change(&ability.program))
    );
}

#[test]
fn the_seen_cards_are_read_by_later_instructions() {
    lowers(&[
        (
            "Sorcery",
            "Target opponent reveals their hand. You may choose a nonland card from it. If you do, that player discards that card. If you don't, that player discards two cards.",
        ),
        (
            "Creature — Elf Shaman",
            "When this creature enters, scry 2, then reveal the top card of your library. If it's a creature card, put it into your hand.",
        ),
        (
            "Creature — Elf Warrior",
            "When this creature enters, each player reveals the top card of their library. For each nonland card revealed this way, put a +1/+1 counter on this creature. Then each player draws a card.",
        ),
        (
            "Creature — Elf Warrior",
            "At the beginning of combat on your turn, each player reveals the top card of their library, then draws a card. For each nonland card revealed this way, put a +1/+1 counter on this creature.",
        ),
    ]);
}

#[test]
fn a_look_at_the_top_cards_of_some_players_stays_refused() {
    refuses(&[(
        "Sorcery",
        "Look at the top card of each opponent's library.",
    )]);
}

/// An entry program holds tapped, counters and a few operations on cards and
/// permanents, so another action as a permanent enters names that limit.
#[test]
fn an_action_as_a_permanent_enters_names_its_gap() {
    let found = refusals("Enchantment", "As this enchantment enters, draw a card.");
    assert!(
        found
            .iter()
            .any(|refusal| refusal.contains("as a permanent enters")),
        "{found:?}"
    );
}

/// One card has only one order, also after the library was read (CR 401.4).
#[test]
fn one_revealed_card_goes_to_the_bottom_without_an_order() {
    lowers(&[(
        "Creature — Elf Shaman",
        "When this creature enters, reveal the top card of your library. If it's a creature card, put it into your hand. Otherwise, you may put it on the bottom of your library.",
    )]);
}

/// The controller saw the cards of another player, so the controller can
/// order them.
#[test]
fn the_controller_orders_the_cards_of_another_player() {
    let text = "Look at the top three cards of target opponent's library, then put them back in any order.";
    lowers(&[("Instant", text)]);
}

/// The engine orders the cards of another player only for a player whom the
/// program showed them. The same program without the look is refused.
#[test]
fn an_order_of_cards_that_were_not_looked_at_is_refused() {
    let text = "Look at the top three cards of target opponent's library, then put them back in any order.";
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = compiler
        .compile(&probe_source("Instant", text), &rules)
        .unwrap();
    let mut program = card
        .abilities
        .into_iter()
        .map(|ability| ability.program)
        .next()
        .unwrap();
    assert!(vizier_rules::library_sight::ordered_selections_are_seen(
        &program
    ));
    let before = program.operations.len();
    program.operations.retain(|operation| {
        !matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::InspectLibraryTop,
                ..
            }
        )
    });
    assert_eq!(program.operations.len() + 1, before);
    assert!(!vizier_rules::library_sight::ordered_selections_are_seen(
        &program
    ));
}

/// Each description of a search finds its own card (CR 701.23h).
#[test]
fn a_search_with_several_descriptions_lowers() {
    lowers(&[
        (
            "Land",
            "{2}, {T}, Sacrifice this land: Search your library for a Forest card and a Plains card, put them onto the battlefield tapped, then shuffle.",
        ),
        (
            "Artifact",
            "{3}, {T}, Sacrifice this artifact: Search your library for an Island card, a Swamp card, and a Mountain card. Reveal those cards, put them into your hand, then shuffle.",
        ),
    ]);
}

/// Moves that happen together form one batch of their owners' moves.
#[test]
fn moves_that_happen_together_lower() {
    lowers(&[(
        "Instant",
        "Look at the top five cards of your library. Put up to two of them into your hand and the rest into your graveyard. You lose 2 life.",
    )]);
}

/// A search of several zones of the searcher is one search of a set of zones.
#[test]
fn a_search_of_several_zones_lowers() {
    lowers(&[
        (
            "Sorcery",
            "Search your library and graveyard for a basic land card and a card named Jiang Yanggu, reveal them, put them into your hand, then shuffle.",
        ),
        (
            "Legendary Creature — Human Cleric",
            "When this creature enters, you may search your library and/or graveyard for a card named Teferi, Timebender, reveal it, and put it into your hand. If you search your library this way, shuffle.",
        ),
    ]);
}

/// Each creature's controller walks their own library in turn (rules 608.2c
/// and 608.2h). A walk whose description reads the visited object is refused,
/// since its player chooses an order that no decision asks for. A walk for
/// each player of a loop still faults.
#[test]
fn a_walk_within_a_loop_over_objects_lowers() {
    lowers(&[(
        "Instant",
        "Exile two target creatures. For each of those creatures, its controller reveals cards from the top of their library until they reveal a creature card, puts that card onto the battlefield, then shuffles the rest into their library.",
    )]);
    for (type_line, text, gap) in [
        (
            "Sorcery",
            "Exile up to one target artifact, up to one target creature, up to one target enchantment, up to one target planeswalker, and/or up to one target land. For each permanent exiled this way, its controller reveals cards from the top of their library until they reveal a card that shares a card type with it, puts that card onto the battlefield, then shuffles.",
            "order of the objects of one player in a loop",
        ),
        (
            "Scheme",
            "When you set this scheme in motion, each opponent reveals cards from the top of their library until they reveal a creature card. Choose one of the revealed creature cards and put it onto the battlefield under your control. Put all other cards revealed this way into their owners' graveyards.",
            "library walk within a loop",
        ),
    ] {
        let refusals = refusals(type_line, text);
        assert!(
            refusals.iter().any(|refusal| refusal.contains(gap)),
            "{refusals:?}"
        );
    }
}

/// A search of the top cards looks through those alone, and the player finds a
/// card among them (CR 701.23a and 701.23d).
#[test]
fn a_search_of_the_top_cards_lowers() {
    lowers(&[(
        "Sorcery",
        "Search the top third of your library, rounded up, for a card. Put that card into your hand, then shuffle.",
    )]);
}

/// The kept decision of a trigger takes no card to exile, so the program asks
/// and then searches (CR 608.2d).
#[test]
fn an_optional_search_that_exiles_asks_in_place() {
    lowers(&[(
        "Creature — Dragon",
        "When this creature enters, you may search your library for an artifact card, exile it, then shuffle.\nWhen this creature dies, you may put the exiled card into its owner's hand.",
    )]);
}

/// A permanent stands for one description of the printed permanents, so the
/// players choose them in the program (CR 608.2d and 701.21a).
#[test]
fn a_sacrifice_of_several_descriptions_lowers() {
    lowers(&[
        (
            "Instant",
            "Target player sacrifices an artifact and a land of their choice.",
        ),
        (
            "Sorcery",
            "Each player sacrifices an artifact, a creature, an enchantment, a land, and a planeswalker of their choice.",
        ),
    ]);
}

/// A mill shows its cards to all, so a later order of graveyard cards has a
/// root (CR 401.4).
#[test]
fn an_order_after_a_mill_lowers() {
    lowers(&[(
        "Enchantment",
        "At the beginning of your upkeep, mill three cards. Then if your library has no cards in it, exile this enchantment and put five cards from your graveyard on top of your library in any order.",
    )]);
}

/// Only one branch of a condition runs, so the question of one does not
/// precede the other (CR 608.2c).
#[test]
fn a_question_of_another_branch_does_not_precede() {
    lowers(&[(
        "Instant",
        "Target player sacrifices a creature or planeswalker of their choice.\nDelirium — If there are four or more card types among cards in your graveyard, instead that player sacrifices a creature and a planeswalker of their choice.",
    )]);
}

/// A choice of a card changes no zone, so its library position is measured on
/// the library as it stands (CR 401.7).
#[test]
fn a_card_goes_third_after_a_hand_choice() {
    lowers(&[(
        "Sorcery",
        "Target player reveals their hand. You choose a nonland card from it. That player puts that card into their library third from the top.",
    )]);
}

/// A payment that only looks can be accepted also on an empty zone, and a
/// shuffle that only reads follow keeps its place (CR 608.2c).
#[test]
fn a_look_as_a_payment_and_a_last_shuffle_lower() {
    lowers(&[
        (
            "Enchantment",
            "At the beginning of your upkeep, you may look at the top card of target opponent's library. If you do, you may put that card on the bottom of that player's library.",
        ),
        (
            "Sorcery",
            "Reveal the top card of target opponent's library. If it's a land, you gain 1 life. Then that player shuffles.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
    ]);
}

/// An optional search with several descriptions asks in the program and then
/// searches in the accepted branch (CR 608.2d).
#[test]
fn an_optional_search_with_several_descriptions_lowers() {
    lowers(&[(
        "Creature — Human Warrior",
        "When this creature enters, you may search your library for a card named Alpine Watchdog and/or a card named Igneous Cur, reveal them, put them into your hand, then shuffle.",
    )]);
}

/// A mandatory search that no fixed shape takes binds its found cards.
#[test]
fn a_search_after_an_effect_lowers() {
    lowers(&[(
        "Sorcery",
        "Destroy all creatures, then search target opponent's library for up to three creature cards and put them into their graveyard. Then that player shuffles.",
    )]);
}

/// A clash is one instruction of the staged sequence, so any completed
/// effect can precede it, and it can name the defending player (CR 701.30).
#[test]
fn a_clash_after_an_effect_lowers() {
    lowers(&[
        (
            "Sorcery",
            "Destroy target creature. Clash with an opponent. If you win, you gain life equal to that creature's toughness.",
        ),
        (
            "Legendary Creature — Octopus Rogue",
            "Whenever Node Probe attacks, clash with defending player.",
        ),
    ]);
}

/// A set with the source goes into its owners' libraries, and the program
/// holds the players who shuffle from before the move (CR 701.24c).
#[test]
fn a_shuffle_of_a_set_with_the_source_lowers() {
    lowers(&[
        (
            "Creature — Elemental",
            "{2}{U}, {T}: Put this creature and target creature on top of their owners' libraries, then those players shuffle their libraries.",
        ),
        (
            "Artifact",
            "{2}, {T}: You gain 5 life. Shuffle this artifact and your graveyard into their owner's library.",
        ),
    ]);
}

/// An ability that shuffles and then draws runs on the instruction cursor,
/// and a shuffle that ends the program needs no later step (CR 608.2c).
#[test]
fn a_shuffle_at_either_end_of_a_sequence_lowers() {
    lowers(&[
        (
            "Legendary Creature — Avatar Wizard",
            "{6}: Node Probe's owner shuffles him into their library and draws three cards.",
        ),
        (
            "Sorcery",
            "Reveal the top card of target opponent's library. If it's a land, you gain 1 life. Then that player shuffles.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
    ]);
}

/// A choice of a card from outside the game holds the printed filter as the
/// operands of its action (CR 400.11b).
#[test]
fn a_filtered_wish_lowers() {
    lowers(&[
        (
            "Sorcery",
            "You may reveal a sorcery card you own from outside the game and put it into your hand. Exile Node Probe.",
        ),
        (
            "Sorcery",
            "You may reveal a creature or land card you own from outside the game and put it into your hand. Exile Node Probe.",
        ),
        (
            "Sorcery",
            "You may reveal a multicolored card you own from outside the game and put it into your hand. Exile Node Probe.",
        ),
    ]);
}

/// The payoff of a private look and reveal keeps its captured subjects and
/// its token definitions in the staged program (CR 608.2c).
#[test]
fn a_private_look_admits_a_payoff_with_captures_or_tokens() {
    let text = |payoff: &str| {
        format!(
            "Kinship — At the beginning of your upkeep, you may look at the top card of your library. If it shares a creature type with this creature, you may reveal it. If you do, {payoff}"
        )
    };
    let token = text("create a 2/2 green Wolf creature token.");
    let flying = text("creatures you control gain flying until end of turn.");
    lowers(&[
        ("Creature — Elf Shaman", token.as_str()),
        ("Creature — Elf Shaman", flying.as_str()),
    ]);
}

/// Power and toughness are facts of a creature card, and of no other card
/// (CR 208.1).
#[test]
fn a_power_test_of_creature_cards_lowers() {
    lowers(&[(
        "Sorcery",
        "Return all creature cards with power 2 or less from your graveyard to your hand.",
    )]);
}

/// A target or a chosen card goes to a library position that needs a shuffle,
/// a depth or a decision (CR 401.4, 401.7, 701.24c).
#[test]
fn a_held_card_takes_a_library_position() {
    lowers(&[
        (
            "Sorcery",
            "Draw two cards, then shuffle a card from your hand into your library.",
        ),
        (
            "Sorcery",
            "Target player reveals their hand. You choose a nonland card from it. That player puts that card into their library third from the top.",
        ),
        (
            "Enchantment",
            "When this enchantment enters, the owner of up to one other target nonland permanent puts it on their choice of the top or bottom of their library.",
        ),
        (
            "Instant",
            "Reveal any number of white cards in your hand. You gain 2 life for each card revealed this way.",
        ),
        (
            "Instant",
            "Counter target spell. You may shuffle up to one target card from your graveyard into your library.",
        ),
    ]);
}

/// Several cards can reach one library, where their owner orders them, and the
/// typed tree does not tell "all cards" from "any number of cards".
#[test]
fn several_positions_stay_refused_and_an_open_public_count_lowers() {
    refuses(&[(
        "Instant",
        "For each attacking creature, its owner puts it on their choice of the top or bottom of their library.",
    )]);
    lowers(&[(
        "Instant",
        "Choose target card in a graveyard other than a basic land card. Search its owner's graveyard, hand, and library for all cards with the same name as that card and exile them. Then that player shuffles.",
    )]);
}
