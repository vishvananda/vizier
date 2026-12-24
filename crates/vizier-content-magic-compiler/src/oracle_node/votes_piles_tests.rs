use crate::oracle_node::CompilePath;
use crate::{CardSource, OracleGrammarCompiler};

fn assert_node(kind: &str, text: &str) {
    assert_node_costing(kind, "{0}", text);
}

fn assert_node_costing(kind: &str, mana_cost: &str, text: &str) {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000b057", "name": "Ballot Probe",
        "layout": "normal", "mana_cost": mana_cost, "type_line": kind,
        "power": "2", "toughness": "2", "oracle_text": text, "keywords": [],
    }))
    .unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        super::tests::audit(kind, text)
    );
    let card = card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked)
        .unwrap_or_else(|error| panic!("catalog {text}: {error:?}"));
}

/// Each text must refuse, and name the engine part that it needs.
fn assert_gap(kind: &str, text: &str, gap: &str) {
    let audits = super::tests::audit(kind, text);
    assert!(
        !audits.iter().all(super::AbilityAudit::admitted),
        "{text}: {audits:?}"
    );
    assert!(format!("{audits:?}").contains(gap), "{text}: {audits:?}");
}

#[test]
fn a_coin_receipt_serves_each_later_reader() {
    assert_node(
        "Sorcery",
        "Flip a coin. If you win the flip, Ballot Probe deals 1 damage to each creature and each \
         player. If you lose the flip, each player draws a card.",
    );
    assert_node(
        "Creature — Goblin",
        "Whenever this creature attacks, flip three coins. For each flip you win, create a 1/1 \
         red Goblin creature token that's tapped and attacking.",
    );
}

#[test]
fn a_series_until_a_loss_is_a_receipt() {
    assert_node(
        "Creature — Cyclops",
        "At the beginning of combat on your turn, flip a coin until you lose a flip.",
    );
    assert_node("Sorcery", "Flip a coin.");
}

#[test]
fn what_each_visit_did_is_read_by_player() {
    assert_node(
        "Creature — Rabbit",
        "{T}: Each player may draw a card, then each player who drew a card this way gains 1 life.",
    );
    assert_node(
        "Sorcery",
        "Each player may discard their hand and draw five cards. Then Ballot Probe deals 5 damage \
         to each opponent who discarded their hand this way.",
    );
    assert_node(
        "Creature — Human",
        "At the beginning of your end step, draw a card. Each player may put a land card from \
         their hand onto the battlefield, then each opponent who didn't draws a card.",
    );
}

#[test]
fn two_piles_are_a_choice_of_objects_and_a_choice_of_one_pile() {
    assert_node(
        "Sorcery",
        "Separate all creatures target player controls into two piles. Destroy all creatures in \
         the pile of that player's choice. They can't be regenerated.",
    );
    assert_node(
        "Sorcery",
        "Separate all creature cards in your graveyard into two piles. Exile the pile of an \
         opponent's choice and return the other to the battlefield.",
    );
    assert_node(
        "Sorcery",
        "Reveal the top four cards of your library. An opponent separates those cards into two \
         piles. Put one pile into your hand and the other into your graveyard.",
    );
}

/// A pile of library cards can be face down: the player who does not separate
/// it never sees its cards (rule 701.20e).
#[test]
fn library_cards_can_make_a_face_down_pile() {
    assert_node(
        "Sorcery",
        "Target opponent looks at the top four cards of your library and separates them into a \
         face-down pile and a face-up pile. Put one pile into your hand and the other into your \
         graveyard.",
    );
    assert_node(
        "Creature — Sphinx",
        "When this creature enters, look at the top five cards of your library and separate them \
         into a face-down pile and a face-up pile. An opponent chooses one of those piles. Put \
         that pile into your hand and the other into your graveyard.",
    );
}

/// "They" is the chosen opponent. The node asks for "an opponent" again.
#[test]
fn piles_of_a_chosen_opponent_stay_refused() {
    assert_gap(
        "Sorcery",
        "Choose an opponent. They look at the top four cards of your library and separate them \
         into a face-down pile and a face-up pile. Put one pile into your hand and the other \
         into your graveyard.",
        "no record of the chosen opponent",
    );
}

#[test]
fn piles_for_each_player_name_the_engine_part() {
    assert_gap(
        "Sorcery",
        "Each opponent separates the creatures they control into two piles. For each opponent, \
         you choose one of their piles. Each opponent sacrifices the creatures in their chosen \
         pile.",
        "for each player",
    );
}

#[test]
fn a_flip_that_destroys_the_damaged_creature_is_a_receipt() {
    assert_node(
        "Artifact Creature — Construct",
        "Whenever this creature deals combat damage to a creature, flip a coin. If you win the \
         flip, destroy that creature.",
    );
}

#[test]
fn a_sacrifice_paid_up_to_a_number_of_times_is_one_choice() {
    // The spell draws the X of its cost.
    assert_node_costing(
        "Instant",
        "{X}{U}",
        "Draw X cards. For each card drawn this way, discard a card unless you sacrifice a \
         permanent.",
    );
}

#[test]
fn a_tap_outside_a_declaration_and_a_mayhem_cost_are_facts() {
    assert_node(
        "Enchantment",
        "Whenever a creature an opponent controls becomes tapped, if it isn't being declared as an \
         attacker, you may draw a card.",
    );
    assert_node(
        "Sorcery",
        "All creatures get -2/-2 until end of turn. If this spell's mayhem cost was paid, \
         creatures your opponents control get -2/-2 until end of turn instead.",
    );
}

#[test]
fn a_triggered_ability_holds_its_vote() {
    assert_node(
        "Creature — Human",
        "Whenever this creature attacks, starting with you, each player votes for profit or \
         security. You create a number of Treasure tokens equal to twice the number of profit \
         votes. Put a number of +1/+1 counters on each creature you control equal to the number \
         of security votes.",
    );
}

#[test]
fn each_unlowered_procedure_names_its_engine_part() {
    assert_gap(
        "Sorcery",
        "Secret council — Each player secretly votes for truth or consequences, then those votes \
         are revealed. You draw cards equal to the number of truth votes.",
        "no hidden ballot before the votes are revealed",
    );
}

#[test]
fn a_paid_amount_is_one_choice_that_later_instructions_read() {
    assert_node(
        "Instant",
        "You get {E}{E}{E}, then you may pay any amount of {E}. Ballot Probe deals that much \
         damage to target creature.",
    );
    assert_node(
        "Instant",
        "Choose target creature. You get {E}{E}, then you may pay any amount of {E}. The creature \
         gets -1/-1 until end of turn for each {E} paid this way.",
    );
}

#[test]
fn an_additional_vote_is_a_rule_of_its_controller() {
    assert_node(
        "Creature — Human",
        "While voting, you get an additional vote. (The votes can be for different choices or \
         for the same choice.)",
    );
    assert_node(
        "Creature — Human",
        "While voting, you may vote an additional time. (The votes can be for different choices \
         or for the same choice.)",
    );
}

#[test]
fn unblocking_the_attackers_needs_the_bound_source_of_a_combat_trigger() {
    use crate::oracle_node::bindings::{Bindings, Resolution, Scope};
    use crate::oracle_node::context::Lowering;

    let operation: oracle_ir_grammar::model::ir::Operation =
        serde_json::from_value(serde_json::json!({"kind":"Keyword","args":{
            "actor":{"kind":"One","args":{"kind":"AbilityController"}},
            "action":{"RemoveFromCombatUnblocking":{"object":{"kind":"Source"}}}
        }}))
        .unwrap();
    for (resolution, source_event) in [
        (Resolution::Activated, true),
        (Resolution::Triggered, false),
    ] {
        let mut scope = Scope {
            resolution,
            source_event,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        assert!(
            super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation)
                .is_err()
        );
    }
}
