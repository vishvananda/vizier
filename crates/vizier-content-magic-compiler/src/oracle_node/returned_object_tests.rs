//! The one card that an instruction returns from exile is "it" for the
//! instructions and the delayed triggers that follow (rules 400.7j, 603.7c
//! and 608.2c).
use super::context::Lowering;
use super::context::NodeCapability;
use super::frame;
use super::tests::audit;
use oracle_ir_grammar::model::ir;

fn lowers(text: &str) {
    let audits = audit("Sorcery", text);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_returned_card_is_named_by_later_instructions() {
    lowers("Exile target creature. Return it to the battlefield under your control. Tap it.");
    lowers(
        "Exile target creature. Return it to the battlefield under its owner's control. Exile it \
         at the beginning of the next end step.",
    );
    // Two returned cards are no one card.
    let audits = audit(
        "Sorcery",
        "Exile two target creatures. Return those cards to the battlefield under your control. \
         Tap it.",
    );
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability
                == NodeCapability::Engine("one object of a group of targets"))
    );
}

#[test]
fn a_card_exiled_with_counters_is_named_by_later_instructions() {
    // Rule 122.6: the counters come with the card that the move brought.
    lowers("Exile target creature with three time counters on it. Tap it.");
    let creature = "When this creature enters, reveal cards from the top of your library until \
                    you reveal a nonland card with mana value 3 or greater. Exile that card with \
                    three time counters on it. If it doesn't have suspend, it gains suspend. Put \
                    the rest of the revealed cards on the bottom of your library in a random \
                    order.";
    let audits = audit("Creature \u{2014} Human", creature);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{creature}"
    );
}

#[test]
fn the_token_of_a_copy_made_in_a_branch_leaves_at_a_later_step() {
    // Rule 603.7c: the delayed trigger holds the object that its creation
    // made, and "the token" names no other one.
    let copy = "Whenever this creature attacks, you may exile target creature card with lesser \
                power from your graveyard. If you do, create a token that's a copy of that card \
                and that's tapped and attacking. Exile the token at end of combat.";
    let audits = audit("Creature \u{2014} Hydra", copy);
    assert!(audits.iter().all(|audit| audit.lowered.is_some()), "{copy}");
}

#[test]
fn an_offered_exile_is_named_by_a_later_instruction() {
    // Rule 400.7j: the later words name the object that the exile made.
    for text in [
        "Whenever this creature attacks, you may exile a card from a graveyard. If a creature \
         card was exiled this way, you may have this creature become a copy of that card until \
         end of turn.",
        "Whenever you sacrifice a Clue, you may have this creature become a copy of a creature \
         card exiled with it until end of turn.",
    ] {
        let audits = audit("Creature \u{2014} Shapeshifter", text);
        assert!(audits.iter().all(|audit| audit.lowered.is_some()), "{text}");
    }
}

#[test]
fn a_search_of_the_block_was_made_when_its_program_reads_it() {
    // Rule 701.23a: "if you search your library this way".
    let creature = "When this creature enters, you may search your library for a basic land card \
                    and put it onto the battlefield tapped. If you search your library this way, \
                    put this creature on the bottom of its owner's library, then shuffle.";
    let audits = audit("Creature \u{2014} Human", creature);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{creature}"
    );
}

#[test]
fn the_players_who_shuffled_by_choice_are_those_who_did() {
    // Rule 608.2c: "each player who does" reads who accepted the offer.
    let spell = "Each player may shuffle their hand and graveyard into their library. Each \
                 player who does draws seven cards.";
    let audits = audit("Sorcery", spell);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{spell}"
    );
}

#[test]
fn the_card_where_a_reveal_ended_is_cast_after_its_exile() {
    // Rule 400.7j: "the exiled card" is the one card that the move brought.
    let spell = "Shuffle your library, then reveal cards from the top of it until you reveal a \
                 nonland card. Exile that card and put the rest on the bottom of your library in a \
                 random order. You may cast the exiled card without paying its mana cost.";
    let audits = audit("Sorcery", spell);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{spell}"
    );
}

/// A spell of these instructions. The grammar reads "who does" only before a
/// draw, so the other consumers are written as IR.
fn lowers_program(instructions: &[serde_json::Value]) -> bool {
    let spell: ir::Ability = serde_json::from_value(serde_json::json!({"kind":"Spell","args":{
        "announcement":{"targets":[]}, "body":{"instructions":instructions}
    }}))
    .expect("spell");
    frame::lower_ability(&mut Lowering::default(), &spell).is_ok()
}

/// "Each player may shuffle their hand and graveyard into their library."
fn offer() -> serde_json::Value {
    let visited = serde_json::json!({"kind":"Bound","args":0});
    let zone = |zone: &str| {
        serde_json::json!({"kind":"Zone","args":{"scope":{"Players":{
            "players":{"kind":"One","args":visited}, "zone":zone}},
            "kind":"Card","filter":{"kind":"Any"}}})
    };
    serde_json::json!({"kind":"ForEachPlayer","args":{
        "players":{"kind":"All"}, "binding":0, "in_chosen_direction":false,
        "body":{"instructions":[{"kind":"Optional","args":{"decider":visited, "body":{"instructions":[
            {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"Move","args":{
                "objects":{"kind":"Union","args":[zone("Hand"), zone("Graveyard")]},
                "qualifiers":[],
                "destination":{"Library":{"position":"Top","order":"DestinationDefault",
                    "arrival":{"counters":[],"states":[]}}}}}}},
            {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"Shuffle","args":{
                "players":{"kind":"One","args":visited}}}}}
        ]}}}]}
    }})
}

/// "Each player who shuffled this way loses 2 life."
fn those_who_shuffled_lose_life() -> serde_json::Value {
    serde_json::json!({"kind":"Effect","args":{"result":4_294_967_293_u32,"operation":{
        "kind":"LoseLife","args":{"amount":{"kind":"Constant","args":2},
        "players":{"kind":"Matching","args":{"binding":1,"condition":{"kind":"PlayerState",
            "args":{"player":{"kind":"Bound","args":1},"state":"ShuffledThisWay"}}}}}}}})
}

#[test]
fn who_shuffled_is_read_wherever_it_stands_after_the_offer() {
    // Rule 608.2c: the players who accepted the offer are those who shuffled.
    let gain = serde_json::json!({"kind":"Effect","args":{"result":4_294_967_292_u32,"operation":{
        "kind":"GainLife","args":{"amount":{"kind":"Constant","args":1},
        "players":{"kind":"One","args":{"kind":"AbilityController"}}}}}});
    assert!(lowers_program(&[offer(), those_who_shuffled_lose_life()]));
    assert!(lowers_program(&[
        offer(),
        gain,
        those_who_shuffled_lose_life()
    ]));
}

#[test]
fn who_shuffled_needs_one_offer_before_it() {
    assert!(!lowers_program(&[those_who_shuffled_lose_life()]));
    assert!(!lowers_program(&[
        offer(),
        offer(),
        those_who_shuffled_lose_life()
    ]));
}

#[test]
fn a_goad_names_the_creature_that_the_move_made() {
    // Rule 400.7j: "goad it" is the new object that the move put there.
    lowers(
        "Put target creature card from your graveyard onto the battlefield. It gains haste. \
         Goad it.",
    );
}

#[test]
fn a_detain_names_the_creature_that_the_move_made() {
    // Rules 400.7j and 701.35: no printed card does this, so no case can.
    lowers("Put target creature card from your graveyard onto the battlefield. Detain it.");
}
