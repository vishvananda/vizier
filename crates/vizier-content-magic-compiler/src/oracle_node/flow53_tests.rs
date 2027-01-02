//! Sequences, decisions and results of earlier instructions.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f053",
        "name": "Flow Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap()
}

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = default_ruleset().unwrap();
    OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source(type_line, text), &rules)
        .map_err(|coverage| format!("{coverage:?}"))
}

/// "An opponent cast a spell" and "it's not your turn" ask about one member
/// of a set, and the set as one answers (CR 608.2c).
#[test]
fn a_test_of_some_player_reads_the_set() {
    for text in [
        "Creatures you control get +2/+0 until end of turn. If it's not your turn, untap those creatures.",
        "Draw a card. Take an extra turn after this one if an opponent cast a blue spell this turn.",
    ] {
        compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// The protector is read from the battle, not from the set of the opponents
/// (CR 310.9).
#[test]
fn a_test_of_the_protector_reads_the_battle() {
    let text =
        "Choose target battle. If an opponent protects it, remove three defense counters from it.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
}

/// "Those cards" of a grouped event are its members (CR 603.2c). A move of the
/// program itself has no such members.
#[test]
fn a_measure_of_those_cards_reads_the_members_of_the_event() {
    let text = "Whenever one or more cards leave your graveyard, you may create a 1/1 black and green Insect creature token, then put a number of +1/+1 counters on it equal to the greatest mana value among those cards. Do this only once each turn.";
    compile("Creature — Insect", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "When this creature enters, you mill three cards, then you lose life equal to the total mana value of those cards.";
    assert!(compile("Creature — Insect", text).is_err());
}

/// "It's not your turn" is one test of the controller with its two results
/// exchanged, and "an opponent's turn" is one test of the active player (CR
/// 102.1). Neither visits the players.
#[test]
fn a_turn_of_another_player_is_one_test() {
    for turn in ["it's not your turn", "it's an opponent's turn"] {
        let text = format!("Whenever you cast a spell, if {turn}, draw a card.");
        let card = compile("Creature — Bear", &text).unwrap_or_else(|error| panic!("{error}"));
        let condition = card.abilities[0]
            .condition_program
            .as_ref()
            .unwrap_or_else(|| panic!("{text}: no condition"));
        assert!(
            !condition
                .operations
                .iter()
                .any(|operation| matches!(operation, vizier_rules::Operation::ForEach { .. })),
            "{text}: {condition:?}"
        );
    }
}

/// Several dealers damage one announced target, also when the target is
/// optional or can be a player (CR 608.2b, 115.4). Two recipients stay refused.
#[test]
fn damage_from_each_takes_one_announced_target() {
    for text in [
        "Each Dragon creature you control deals damage equal to its power to target player or planeswalker.",
        "Choose up to one target creature or planeswalker. Each creature with power 4 or greater you control deals damage equal to its power to that permanent.",
    ] {
        compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
    }
    let text = "Choose up to two target creatures. Each creature you control deals damage equal to its power to those creatures.";
    assert!(compile("Sorcery", text).is_err());
}

/// An activated ability that can add no mana uses the stack, so its player is
/// asked while it resolves (CR 605.1a).
#[test]
fn an_ability_that_adds_no_mana_asks_while_it_resolves() {
    let text = "{1}, {T}: An opponent gains control of this artifact.";
    compile("Artifact", text).unwrap_or_else(|error| panic!("{error}"));
    // With mana in the program the ability stays a mana ability.
    let text = "{1}, {T}: Add {G}. An opponent gains control of this artifact.";
    assert!(compile("Artifact", text).is_err());
}

/// Heist draws, chooses, exiles face down and grants the cast in one program.
#[test]
fn heist_lowers_once_or_twice_in_one_program() {
    for text in [
        "Heist target opponent's library.",
        "Heist target opponent's library twice.",
    ] {
        compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// "Do A or pay mana. When you do, ..." offers both under one empty option, and
/// the two options create one ability (CR 603.12, 118.3).
#[test]
fn a_declinable_choice_of_an_action_or_mana_lowers() {
    for text in [
        "When this creature enters, you may discard a card or pay {2}. When you do, destroy target Room.",
        "Whenever this creature attacks, you may sacrifice a Food or pay {2}{W}. When you do, tap target creature an opponent controls.",
    ] {
        compile("Creature — Insect", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// A move in a "may" can be offered when it moves the card that the program
/// just exiled, or every card of a set of the hand, which may be empty.
#[test]
fn a_may_move_of_an_exiled_card_or_of_a_whole_set_lowers() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Exile the top card of your library. If it's a permanent card, you may put it onto the battlefield. If you do, repeat this process.",
        ),
        (
            "Sorcery",
            "Seek two cards. You may shuffle them into your library. If you do, seek two cards.\nYou have no maximum hand size for the rest of the game.",
        ),
        (
            "Enchantment",
            "At the beginning of your end step, you may reveal your hand and put all land cards from it onto the battlefield. If you do, discard your hand.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// Another player can be offered a choice among the permanents on the
/// battlefield, which everyone sees.
#[test]
fn another_player_may_choose_a_creature_they_control() {
    let text = "Flow Probe deals 3 damage to target player or planeswalker. That player or that planeswalker's controller may choose a creature they control and have Flow Probe deal that damage to it instead.";
    compile("Instant", text).unwrap_or_else(|error| panic!("{error}"));
}

/// "You may instead" in place of a draw: a search, or a choice of the kind of
/// card to reveal, run as the body of the draw rule (CR 614.11).
#[test]
fn an_optional_body_in_place_of_a_draw_lowers() {
    for text in [
        "If you would draw a card, you may instead choose land or nonland and reveal cards from the top of your library until you reveal a card of the chosen kind. Put that card into your hand and put all other cards revealed this way on the bottom of your library in any order.",
        "As long as this enchantment has six or more quest counters on it, if you would draw a card, you may instead search your library for a card, put that card into your hand, then shuffle.",
    ] {
        compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// "Move any number of counters" asks for the number as they move.
#[test]
fn a_chosen_number_of_counters_moves() {
    let text = "Move any number of +1/+1 counters from target creature onto another target creature with the same controller.";
    compile("Instant", text).unwrap_or_else(|error| panic!("{error}"));
}

/// "Counter up to two target spells" counters each announced spell.
#[test]
fn several_announced_spells_are_countered() {
    compile("Instant", "Counter up to two target spells.")
        .unwrap_or_else(|error| panic!("{error}"));
}

/// Assimilate is a move with a counter and a continuous effect on the card
/// that arrives.
#[test]
fn assimilate_lowers_as_a_move_and_an_effect() {
    compile(
        "Sorcery",
        "Assimilate target creature card from a graveyard.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// "For each creature it devoured" reads the number that the permanent
/// recorded as it entered.
#[test]
fn a_devourer_reads_what_it_devoured() {
    compile(
        "Creature — Elemental",
        "Devour 1\nWhen this creature enters, draw a card for each creature it devoured.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The record is one number, so a count of one kind of creature is refused.
#[test]
fn a_count_of_devoured_goblins_is_refused() {
    compile(
        "Creature — Dragon",
        "Devour 1\nWhen this creature enters, it deals damage to any target equal to \
         twice the number of Goblins it devoured.",
    )
    .unwrap_err();
}

/// The engine admits a discard count that a trigger reads from its source.
#[test]
fn a_targeted_discard_reads_what_the_source_devoured() {
    compile(
        "Creature — Elemental",
        "Devour 2\nWhen this creature enters, target player discards a card for each creature it \
         devoured.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Epic is one non-intrinsic trigger beside the spell ability (rule 702.50a).
/// The spell program says nothing of it.
#[test]
fn epic_adds_a_companion_trigger_to_its_spell() {
    let card = compile("Sorcery", "Each player loses 1 life.\nEpic")
        .unwrap_or_else(|error| panic!("{error}"));
    let [spell, companion] = card.abilities.as_slice() else {
        panic!("one spell ability and one companion")
    };
    assert!(spell.intrinsic && !companion.intrinsic);
    assert_eq!(
        companion.program,
        vizier_content_magic::casualty::copy_program()
    );
}

/// Only the resolving spell can have epic, so an ability refuses it.
#[test]
fn epic_in_an_ability_is_refused() {
    compile(
        "Creature — Elemental",
        "When this creature enters, each player loses 1 life.\nEpic",
    )
    .unwrap_err();
}

/// "Those creatures" of a delayed trigger are the set that an earlier
/// instruction took as it was applied (rules 608.2c and 603.7c).
#[test]
fn a_delayed_sacrifice_takes_the_affected_set() {
    let text = "Attacking creatures get +1/+0 until end of turn. Sacrifice those creatures at \
                the beginning of the next end step.";
    let card = compile("Instant", text).unwrap_or_else(|error| panic!("{error}"));
    assert!(card.abilities.iter().any(|ability| !ability.intrinsic));
}

/// "That card" of a scan that stops at one card is an object, for a number of
/// it and for a move of it (rule 608.2c).
#[test]
fn that_card_of_a_scan_is_one_object() {
    for text in [
        "Exile cards from the top of your library until you exile a nonland card. Flow Probe \
         deals damage to any target equal to that card's mana value.",
        "Exile cards from the top of your library until you exile a permanent card. Put that \
         card onto the battlefield or into your hand.",
    ] {
        compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// New targets commit with the draws and life changes beside them. The other
/// instructions before or after them run in their order (rules 115.7 and
/// 608.2c).
#[test]
fn new_targets_within_a_sequence() {
    for text in [
        "Change the target of target spell with a single target. You lose life equal to that \
         spell's mana value.",
        "Change the target of target activated ability with a single target.\nDraw a card.",
    ] {
        compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    for text in [
        "Change the target of target spell with a single target. Untap target creature.",
        "Draw a card. Change the target of target spell with a single target.",
        "Change the target of target spell with a single target unless that spell's controller \
         pays {2}.",
    ] {
        compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// Control of a spell changes before its new targets are chosen. New targets
/// at random are another rule (rules 115.7 and 608.2c).
#[test]
fn control_of_a_target_spell_with_new_targets() {
    for text in [
        "Gain control of target spell. You may choose new targets for it.",
        "Gain control of target noncreature spell. You may choose new targets for it.",
    ] {
        compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    compile(
        "Instant",
        "Gain control of target spell that targets only a single permanent or player. Copy it, \
         then reselect the targets at random for the spell and the copy.",
    )
    .unwrap_err();
}

/// "That creature's controller" is the player that a rebuild of a later
/// question kept: a prevention effect changes no controller, and a creature
/// that left keeps its last one (rules 608.2c and 608.2h).
#[test]
fn a_controller_read_that_stays_true_is_kept() {
    for (type_line, text) in [
        (
            "Instant",
            "Prevent all damage target creature would deal this turn. That creature's controller \
             may sacrifice a land of their choice. If the player does, they may copy this spell \
             and may choose a new target for that copy.",
        ),
        (
            "Artifact",
            "{2}{U}, {T}: Put target creature on the bottom of its owner's library. That \
             creature's controller reveals cards from the top of their library until they reveal \
             a creature card. The player puts that card onto the battlefield and the rest on the \
             bottom of their library in any order.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    // The countered spell's controller reveals and may cast: no rebuild of
    // that question is shown to work.
    let text = "Counter target instant or sorcery spell. Its controller reveals cards from the \
                top of their library until they reveal an instant or sorcery card. That player \
                may cast that card without paying its mana cost. Then the player shuffles.";
    let found = compile("Instant", text).expect_err(text);
    assert!(
        found.contains("controller read before a control change"),
        "{found}"
    );

    // A change of control before the removal gives another last controller.
    let text = "{2}{U}, {T}: Gain control of target creature. Put that creature on the bottom of \
                its owner's library. Its controller reveals cards from the top of their library \
                until they reveal a creature card. The player puts that card onto the \
                battlefield and the rest on the bottom of their library in any order.";
    let found = compile("Artifact", text).expect_err(text);
    assert!(
        found.contains("controller read before a control change"),
        "{found}"
    );
}

/// "That many" after a discard by each player is the number of that player
/// (rules 608.2c and 701.9a).
#[test]
fn a_later_instruction_reads_each_players_own_discard() {
    for text in [
        "Each player discards all the cards in their hand, then draws that many cards minus one.",
        "Each player discards all the cards in their hand, then creates that many 2/2 black \
         Zombie creature tokens.",
        "Each opponent discards all the cards in their hand, then draws that many cards.",
    ] {
        compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// "Each player who can't discards a card": the players who sacrificed
/// nothing discard together (rules 101.4 and 608.2c).
#[test]
fn players_who_did_not_sacrifice_discard() {
    for text in [
        "Each player sacrifices a creature or planeswalker of their choice. Each player who \
         can't discards a card.",
        "Each opponent sacrifices a creature of their choice. Then each opponent who didn't \
         sacrifice a creature discards two cards.",
    ] {
        compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// A computed amass after another instruction is read after it (rule
/// 608.2c). Another player as its actor is read from a removed object.
#[test]
fn a_computed_amass_follows_another_instruction() {
    let text = "Draw two cards, then amass Zombies X, where X is the number of cards in your \
                hand.";
    compile("Instant", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "When this creature enters, destroy up to one other target creature. Its \
                controller amasses Goblins X, where X is that creature's power. If \
                you controlled that creature, draw a card. (To amass Goblins X, that player puts \
                X +1/+1 counters on an Army they control. It's also a Goblin. If they don't \
                control an Army, they create a 0/0 black Goblin Army creature token first.)";
    let found = compile("Creature — Goblin", text).expect_err(text);
    assert!(
        found.contains("computed amass by another player"),
        "{found}"
    );
}

/// Each owner in turn may cast their exiled cards (rule 608.2g). An act that
/// the players do at the same time is not run player by player (rule 101.4).
#[test]
fn a_cast_in_a_player_loop_runs_pass_by_pass() {
    let text = "When this creature enters, exile target spell with mana value 4 or less.\nWhen \
                this creature leaves the battlefield, the exiled card's owner may cast that card \
                without paying its mana cost.";
    compile("Creature — Spirit", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "Each player may discard two cards and draw a card.";
    let found = compile("Sorcery", text).expect_err(text);
    assert!(found.contains("inside a player loop"), "{found}");
}

/// One of the printed pairs is chosen as the instruction resolves (rule
/// 608.2d). The pair for an enchanted creature has its own owner, which
/// runs an activated ability only.
#[test]
fn a_printed_pair_of_power_and_toughness_is_a_resolution_choice() {
    let text = "{1}: This creature gets +1/-1 or -1/+1 until end of turn.";
    compile("Creature — Shapeshifter", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "When this creature is turned face up, target creature gets +2/-2 or -2/+2 until \
                end of turn.";
    compile("Creature — Illusion", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "Enchant creature\nWhen this Aura enters, enchanted creature gets +1/-1 or -1/+1 \
                until end of turn.";
    let found = compile("Enchantment — Aura", text).expect_err(text);
    assert!(found.contains("printed pairs"), "{found}");
}

/// The player whom the instruction names chooses the number (rule 608.2d).
/// With no printed bound, each number that the engine offers can be chosen.
#[test]
fn a_named_player_chooses_a_number_in_a_resolution() {
    let text = "Choose a number. Destroy all artifacts and creatures with mana value equal to \
                that number. Then target player reveals their hand and discards all nonland cards \
                with mana value equal to the number.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "Target opponent chooses a number. You may have that player lose that much life. \
                If you don't, that player sacrifices all but that many permanents of their choice.";
    compile("Sorcery — Arcane", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "Choose a number. Destroy all creatures.";
    let found = compile("Sorcery", text).expect_err(text);
    assert!(found.contains("no instruction reads"), "{found}");
}

/// A choice after a completed vote waits like each other choice of a
/// sequence, and a ballot may follow another instruction (rules 608.2c and
/// 701.38a). A second ballot is not admitted.
#[test]
fn a_payoff_of_a_vote_may_ask_again() {
    let text = "Will of the council — Starting with you, each player votes for death or torture. \
                If death gets more votes, each opponent sacrifices a creature of their choice. If \
                torture gets more votes or the vote is tied, each opponent loses 4 life.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
    let after = format!("Draw a card.\n{text}");
    compile("Sorcery", &after).unwrap_or_else(|error| panic!("{error}"));
    let twice = format!("{text}\n{text}");
    let found = compile("Sorcery", &twice).expect_err(&twice);
    assert!(found.contains("no second vote"), "{found}");
}

/// The controller names each friend, and a loop over friends or foes takes
/// what the members give by one action (rules 101.4 and 608.2e). Another
/// pair of words is no such choice.
#[test]
fn friend_or_foe_lowers_also_when_the_foes_discard_their_hands() {
    let text = "For each player, choose friend or foe. Each friend puts a +1/+1 counter on each \
                creature they control. Each foe chooses one untapped creature they control, then \
                taps the rest.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "For each player, choose friend or foe. Each friend draws two cards. Each foe \
                discards their hand.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
}

/// A life total is exchanged with the power or toughness of the source
/// (rule 701.12g). The grammar reads no other form.
#[test]
fn life_is_exchanged_with_the_toughness_of_the_source() {
    let text = "{T}: Exchange your life total with this creature's toughness.";
    compile("Creature", text).unwrap_or_else(|error| panic!("{error}"));
}

/// Rules 608.2c and 608.2d: a distribution among any number of objects is one
/// instruction of the sequence. A recipient that must take part is refused.
#[test]
fn counters_are_distributed_beside_other_instructions() {
    for (type_line, text) in [
        (
            "Instant",
            "Distribute X +1/+1 counters among any number of creatures you control, where \
             X is the amount of {S} spent to cast this spell. Then draw a card for each \
             creature you control with power 4 or greater.",
        ),
        (
            "Sorcery",
            "Return target permanent card from your graveyard to the battlefield, then \
             distribute four +1/+1 counters among any number of creatures and/or Vehicles \
             target player controls.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    let text = "When this creature enters, distribute X +1/+1 counters among it and any \
                number of commanders.";
    let found = compile("Creature — Hydra", text).expect_err(text);
    assert!(
        found.contains("a counter distribution that some object must take part in"),
        "{found}"
    );
}

/// Rules 115.1 and 701.6a: "spell or ability" is one target of any stack
/// object. The grammar keeps no restriction on the new target of Silver
/// Wyvern, so two equal bodies stay refused.
#[test]
fn a_spell_or_ability_is_one_target() {
    let text = "Counter target spell or ability an opponent controls that targets a land you \
                control. If a permanent's ability is countered this way, destroy that \
                permanent.\nDraw two cards.";
    compile("Instant", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "{U}: Change the target of target spell or ability that targets only this \
                creature. The new target must be a creature.";
    let found = compile("Creature — Drake", text).expect_err(text);
    assert!(
        found.contains("one target slot over two kinds of object"),
        "{found}"
    );
}

/// Rules 608.2f and 121.2c: a visit that takes the next card of one library,
/// and the draws of several players, run one player after another. A choice
/// whose actions happen at the same time stays refused.
#[test]
fn a_player_loop_runs_visit_by_visit_when_the_visits_are_ordered() {
    for (type_line, text) in [
        (
            "Creature — Snake",
            "{T}, Sacrifice another creature or an artifact: For each opponent, you mill a \
             card, then return that card from your graveyard to your hand unless that player \
             pays 3 life. (To mill a card, put the top card of your library into your \
             graveyard.)",
        ),
        (
            "Sorcery",
            "Each player shuffles their hand and graveyard into their library. You exile the \
             top ten cards of your library. Then each player draws up to seven cards.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    let text = "Whenever this creature attacks, you and defending player each discard a card \
                or sacrifice a permanent. You draw a card for each land card put into a \
                graveyard this way.";
    let found = compile("Creature — Zombie", text).expect_err(text);
    assert!(found.contains("decision inside a player loop"), "{found}");
}

/// The first axis references the move by result and the other refers to
/// the card in exile. Both must read the same instruction (CR 400.7j).
#[test]
fn a_pump_measures_the_single_exile_on_both_axes() {
    let text = "Whenever this creature attacks, exile the top card of your library. If it's a creature card, this creature gets +X/+Y until end of turn, where X is the exiled creature card's power and Y is its toughness.";
    compile("Creature — Ooze", text).unwrap_or_else(|error| panic!("{error}"));
}

/// "Those cards" of the mill just before are measured, also in a branch.
#[test]
fn a_measure_of_the_cards_of_the_mill_before_lowers() {
    let text = "When this creature enters, target opponent may have you draw three cards. If the player doesn't, you mill three cards, then this creature deals damage to that player equal to the total mana value of those cards.";
    compile("Creature", text).unwrap_or_else(|error| panic!("{error}"));
}

/// The value used by a payment and the object used by its consequence
/// share a single successor parameter (rules 400.7e and 608.2h).
#[test]
fn a_payment_and_return_read_the_same_graveyard_arrival() {
    use vizier_rules::{Operation, QueryKind, ValueType};

    fn inputs(ops: &[Operation], kind: QueryKind) -> Option<&[vizier_rules::Register]> {
        for op in ops {
            if let Operation::Query {
                kind: found,
                inputs,
                ..
            } = op
                && *found == kind
            {
                return Some(inputs);
            }
            for block in vizier_rules::register_flow::blocks(op) {
                if let Some(found) = inputs(block, kind) {
                    return Some(found);
                }
            }
        }
        None
    }

    let text = "Whenever a creature card is put into an opponent's graveyard from anywhere, you may pay life equal to its mana value. If you do, put it onto the battlefield under your control. It's a Warlock in addition to its other types.";
    let card = compile("Creature", text).unwrap_or_else(|error| panic!("{error}"));
    let program = &card.abilities[0].program;
    let [subject] = inputs(&program.operations, QueryKind::ObjectManaValue).unwrap() else {
        panic!("expected one measured card");
    };
    assert_eq!(subject.value_type, ValueType::Object);
    assert!(program.parameters.contains(subject));
    let returned = inputs(&program.operations, QueryKind::ObjectInRegion).unwrap();
    assert_eq!(returned.first(), Some(subject));
}

/// The rest of the arrivals of a move is a difference from what that move
/// put there. The rest of two zones is not: a chosen card of the graveyard
/// would stay there when the chosen cards go on top of the library.
#[test]
fn a_difference_from_the_arrivals_of_a_move_lowers() {
    let text = "Exile target nonlegendary creature, then return it to the battlefield under \
                its owner's control. If it entered under your control, put a +1/+1 counter on \
                it. Otherwise, tap it.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "Search your library and graveyard for five cards and exile the rest. Put the \
                chosen cards on top of your library in any order. You lose half your life, \
                rounded up.";
    let found = compile("Sorcery", text).expect_err(text);
    assert!(
        found.contains("difference from a set that is no zone"),
        "{found}"
    );
}

/// "Put one of the chosen cards onto the battlefield, the other chosen cards
/// into your hand": the one card is a choice from the chosen cards, and the
/// rest leaves out both.
#[test]
fn one_of_the_chosen_cards_and_the_others_lower() {
    let text = "Reveal the top seven cards of your library. Choose from among them a card \
                with flying, a card with first strike, and so on for double strike, \
                deathtouch, haste, hexproof, indestructible, lifelink, menace, reach, \
                trample, and vigilance. Put one of the chosen cards onto the battlefield, \
                the other chosen cards into your hand, and the rest into your graveyard.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
}

/// "... instead if you controlled a Mount as you cast this spell" is one
/// program with two branches: the condition of one mode is the negation of the
/// other's, and the spell keeps its answer.
#[test]
fn a_spell_that_keeps_what_its_caster_controlled_lowers() {
    let text = "Flow Probe deals 2 damage to target attacking or blocking creature. Flow \
                Probe deals 4 damage to that creature instead if you controlled a Mount as \
                you cast this spell.";
    compile("Instant", text).unwrap_or_else(|error| panic!("{error}"));
}

/// A revealed Dragon card and a controlled Dragon are one recorded fact, for
/// a spell and for an entry change. A reveal of another kind is not.
#[test]
fn a_reveal_or_a_permanent_held_as_the_spell_was_cast_lowers() {
    let text = |revealed: &str, held: &str| {
        format!(
            "As an additional cost to cast this spell, you may reveal a {revealed} card \
             from your hand.\nYou gain 2 life. If you revealed a {revealed} card or \
             controlled a {held} as you cast this spell, you gain 4 life."
        )
    };
    compile("Sorcery", &text("Dragon", "Dragon")).unwrap_or_else(|error| panic!("{error}"));
    let entry = "As an additional cost to cast this spell, you may reveal a Dragon card from \
                 your hand.\nThis creature enters with a +1/+1 counter on it if you revealed \
                 a Dragon card or controlled a Dragon as you cast this spell.";
    compile("Creature — Human Warrior", entry).unwrap_or_else(|error| panic!("{error}"));
}

/// Without the optional cost there is no reveal to remember.
#[test]
fn a_reveal_that_no_cost_offers_stays_refused() {
    let text = "You gain 2 life. If you revealed a Dragon card or controlled a Dragon as you \
                cast this spell, you gain 4 life.";
    assert!(compile("Sorcery", text).is_err());
}

/// A copy of one target spell has its own action, which cannot follow new
/// targets. The action that copies an object can.
#[test]
fn a_spell_copy_after_new_targets_copies_the_object() {
    let applies = |text: &str, wanted: vizier_rules::ActionKind| {
        let card = compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        format!("{card:?}").contains(&format!("{wanted:?}"))
    };
    let text = "You may choose new targets for target instant or sorcery spell. Then copy that \
                spell. You may choose new targets for the copy.";
    assert!(applies(text, vizier_rules::ActionKind::CopyStackObject));
    assert!(!applies(text, vizier_rules::ActionKind::CopyTargetSpell));
    let alone = "Copy target instant or sorcery spell. You may choose new targets for the copy.";
    assert!(applies(alone, vizier_rules::ActionKind::CopyTargetSpell));
}
