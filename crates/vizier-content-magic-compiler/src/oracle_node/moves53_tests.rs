//! Reads of the objects that an earlier instruction moved.
use vizier_rules::Program;

fn compile(oracle_text: &str) -> Option<Program> {
    compiled("Sorcery", oracle_text)
}

fn compiled(type_line: &str, oracle_text: &str) -> Option<Program> {
    card(type_line, oracle_text).map(|card| card.abilities[0].program.clone())
}

fn card(type_line: &str, oracle_text: &str) -> Option<crate::CompiledCard> {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f053",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": type_line,
        "oracle_text": oracle_text,
        "keywords": [],
    }))
    .expect("card source");
    let rules = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let (_, result) = compiler.compile_with_path(&source, &rules);
    result.ok()
}

fn verified(oracle_text: &str) -> Program {
    let Some(program) = compile(oracle_text) else {
        panic!("refused: {oracle_text}")
    };
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    program
}

#[test]
fn a_second_choice_among_milled_cards_follows_the_first_move() {
    verified(
        "Mill five cards. You may put a creature card and/or a land card from among them \
         into your hand.",
    );
}

#[test]
fn a_count_of_milled_cards_is_not_refused_after_a_card_moved() {
    verified(
        "Mill a card. You may put a land card milled this way into your hand. You gain 2 \
         life if a Lesson card is milled this way.",
    );
}

#[test]
fn a_count_over_every_pass_of_a_repeated_process_is_refused() {
    assert!(
        compile(
            "Exile the top card of your library. Exile the top card of your library. Exile \
             the top card of your library. If the last card exiled isn't a land card, repeat \
             this process. Create a 1/1 red Warrior creature token for each nonland card \
             exiled this way."
        )
        .is_none()
    );
}

#[test]
fn later_instructions_read_the_cards_of_a_hand_that_was_seen() {
    for text in [
        "Look at target player's hand and choose up to two cards from it. That player \
         discards those cards.",
        "Target player reveals three cards from their hand. You choose two of them. That \
         player discards those cards.",
        "Target player reveals two cards at random from their hand, then discards each \
         nonland card revealed this way.",
    ] {
        verified(text);
    }
}

#[test]
fn the_one_revealed_card_is_a_new_permanent_that_can_gain_haste() {
    let program = compiled(
        "Enchantment",
        "At the beginning of your upkeep, reveal the top card of your library. If it's a \
         creature card, put it onto the battlefield. That creature gains haste until end of \
         turn. Sacrifice it at the beginning of the next end step.",
    );
    assert!(program.is_some());
}

#[test]
fn a_found_card_may_go_to_the_battlefield_in_place_of_the_hand() {
    verified(
        "Search your library for a basic land card and reveal it. You may put that card onto \
         the battlefield tapped if you control a land named Wastes. Otherwise, put that card \
         into your hand. Then shuffle.",
    );
    assert!(
        compile(
            "Roll a d20.\n1—19 | You gain 3 life.\n20 | Search your library for a card. If \
             it's an artifact card, you may put it onto the battlefield. Otherwise, put that \
             card into your hand. Then shuffle."
        )
        .is_none()
    );
}

#[test]
fn a_sweep_of_the_stack_counters_or_exiles_what_a_description_names() {
    for text in [
        "Counter all other spells.",
        "Counter all other spells. Draw a card for each spell countered this way.",
        "Counter all abilities your opponents control.",
        "Exile all other spells and counter all abilities.",
    ] {
        verified(text);
    }
    // A countered spell that goes elsewhere has no sweep.
    assert!(
        compile("Counter all other spells. If a spell is countered this way, exile it instead.")
            .is_none()
    );
}

#[test]
fn an_instruction_reads_the_permanent_of_a_countered_ability() {
    for text in [
        "Counter target activated or triggered ability. If a permanent's ability is countered \
         this way, activated abilities of that permanent can't be activated this turn.",
        "Counter target activated or triggered ability from an artifact source. If a permanent's \
         ability is countered this way, destroy that permanent.",
    ] {
        verified(text);
    }
    // A countered spell has no permanent behind it.
    assert!(
        compile(
            "Counter target spell. If a permanent's ability is countered this way, destroy that \
             permanent."
        )
        .is_none()
    );
}

#[test]
fn the_cards_that_each_opponent_milled_are_one_set() {
    verified(
        "When this creature enters, each opponent mills three cards. Put all creature cards \
         milled this way onto the battlefield face down under your control. They're 2/2 \
         Cyberman artifact creatures.",
    );
}

#[test]
fn a_description_of_described_milled_cards_asks_for_both() {
    verified(
        "Target opponent mills two cards. If two nonland cards that share a color were milled \
         this way, repeat this process.",
    );
}

#[test]
fn a_search_reads_the_name_of_a_card_chosen_from_a_hand() {
    verified(
        "Target player reveals their hand, then you choose a card other than a basic land card \
         from it. Search that player's graveyard, hand, and library for all cards with the same \
         name as the chosen card and exile them. Then that player shuffles.",
    );
}

#[test]
fn that_many_counts_the_cards_of_a_shuffled_graveyard() {
    verified(
        "Shuffle all cards from your graveyard into your library. Target player mills that \
         many cards.",
    );
}

#[test]
fn this_way_counts_the_discards_of_each_player_who_keeps_some() {
    verified(
        "When you set this scheme in motion, each opponent who has more than five cards in \
         hand discards cards equal to the difference. Then if fewer than three cards were \
         discarded this way, you draw three cards.",
    );
}

#[test]
fn this_way_reads_the_cards_that_accepting_players_discarded() {
    verified(
        "At the beginning of your end step, each player may discard a card. Each player who \
         discarded a card this way draws a card. If a creature card was discarded this way, you \
         create a 1/2 white Moogle creature token with lifelink. Then if a noncreature card was \
         discarded this way, put a +1/+1 counter on each Moogle you control.",
    );
}

#[test]
fn this_way_counts_what_an_instruction_took_or_created() {
    verified(
        "At the beginning of your end step, goad each creature your opponents control that's \
         enchanted by an Aura you control. Put a +1/+1 counter on this creature for each creature \
         goaded this way.",
    );
    verified(
        "When you set this scheme in motion, choose up to two target creatures your opponents \
         control. For each one, create a token that's a copy of it. If you created fewer than two \
         tokens this way, create a number of 4/4 colorless Scarecrow artifact creature tokens \
         with vigilance equal to the difference.",
    );
}

#[test]
fn a_reader_names_what_entered_after_a_choice_of_cards() {
    verified(
        "You may put an Aura or Equipment card from your hand or graveyard onto the battlefield. \
         If an Equipment is put onto the battlefield this way, you may attach it to a creature \
         you control.",
    );
}

#[test]
fn a_cast_reads_the_nonland_cards_that_each_opponent_exiled() {
    verified(
        "Each opponent exiles cards from the top of their library until they exile a nonland \
         card. You may cast any number of spells from among those nonland cards without paying \
         their mana costs.",
    );
}

#[test]
fn those_permanents_names_what_a_continuous_effect_took() {
    verified(
        "Permanents you control with counters on them gain hexproof and indestructible until \
         end of turn. Prevent all damage that would be dealt to those permanents this turn. \
         Proliferate.",
    );
}

#[test]
fn a_later_step_excludes_the_object_that_this_exile_made() {
    assert!(
        compiled(
            "Artifact",
            "Whenever a creature enters, if it was cast, exile it, then return all other \
             permanent cards exiled with Node Probe to the battlefield under their owners' \
             control.",
        )
        .is_some()
    );
}

#[test]
fn a_chosen_card_is_still_named_after_it_is_revealed() {
    assert!(
        compiled(
            "Creature",
            "When this creature enters, look at target player's hand. You may choose a nonland \
             card from it. If you do, that player reveals the chosen card, puts it on the bottom \
             of their library, then draws a card.",
        )
        .is_some()
    );
}

#[test]
fn cards_enter_attached_to_the_creature_that_the_spell_returned() {
    verified(
        "Return target creature card from your graveyard to the battlefield, then return up to \
         two target Aura and/or Equipment cards from your graveyard to the battlefield attached \
         to that creature.",
    );
}

/// Each player's top card is revealed, read by the life loss and then moved
/// by one instruction of all players (rules 608.2c, 701.20b).
#[test]
fn each_player_reads_their_revealed_card_before_it_moves() {
    for text in [
        "At the beginning of your upkeep, each player reveals the top card of their library, \
         loses life equal to that card's mana value, then puts it into their hand.",
        "At the beginning of your upkeep, you and target opponent each reveal the top card \
         of your library. You each lose life equal to the mana value of the card revealed by \
         the other player. You each put the card you revealed into your hand.",
        "At the beginning of your end step, two target players each reveal the top card of \
         their library. They each lose life equal to the mana value of the card revealed by \
         the other player. Then they each put the card they revealed into their hand.",
    ] {
        assert!(compiled("Enchantment", text).is_some(), "{text}");
    }
    // After a draw the top cards are not read where the program stands.
    let drawn = "Each player draws a card, then each player reveals the top card of their \
                 library, loses life equal to that card's mana value, then puts it into their \
                 hand.";
    assert!(compile(drawn).is_none());
}

/// A gain of life can be replaced by draws, which move the top card.
#[test]
fn a_gain_of_life_stops_the_read_of_the_top_cards() {
    let gained = "You gain 3 life. Each player reveals the top card of their library, loses \
                  life equal to that card's mana value, then puts it into their hand.";
    assert!(compile(gained).is_none());
}

/// Each player's count is of the cards that this player revealed from their
/// hand (rules 101.4 and 701.20a).
#[test]
fn each_player_counts_the_cards_that_they_revealed() {
    let each = "Each player may reveal any number of creature cards from their hand. Then \
                each player creates a 2/2 green Bear creature token for each card they \
                revealed this way.";
    assert!(compile(each).is_some());
}

/// "The exiled card" of one face-down exile is offered for the cast and then
/// moves to the hand (rules 400.7j and 406.3a).
#[test]
fn the_card_exiled_face_down_is_cast_or_put_into_the_hand() {
    let discover = "Look at the top five cards of your library. Exile one of them face down \
                    and put the rest on the bottom of your library in a random order. You may \
                    cast the exiled card without paying its mana cost if it's an instant spell \
                    with mana value 2 or less. If you don't, put that card into your hand.";
    assert!(compile(discover).is_some());
}

/// An activation observer reads the abilities of the permanent that the
/// source is attached to, with or without a copy (rules 606.3 and 707.10). A
/// copy behind a resolution payment is still refused.
#[test]
fn an_ability_of_the_attached_permanent_is_observed() {
    for (type_line, text) in [
        (
            "Artifact — Equipment",
            "Whenever an ability of equipped creature is activated, if it isn't a mana ability, copy that ability. You may choose new targets for the copy.\nEquip {3}",
        ),
        (
            "Enchantment — Aura",
            "Enchant planeswalker\nEnchanted planeswalker has \"[+1]: Create three 1/1 white Soldier creature tokens.\"\nWhenever you activate a loyalty ability of enchanted planeswalker, creatures you control get +2/+2 and gain vigilance until end of turn.",
        ),
    ] {
        assert!(compiled(type_line, text).is_some(), "{text}");
    }
    let paid = "Equipped creature has haste.\nWhenever an ability of equipped creature is activated, if it isn't a mana ability, you may pay {1}. If you do, copy that ability. You may choose new targets for the copy.\nEquip {2}";
    assert!(compiled("Artifact — Equipment", paid).is_none());
}

/// "Cast up to two sorcery spells from among them": the exiled cards are the
/// offer, and the other words describe the spell (rule 608.2g).
#[test]
fn a_cast_offers_the_cards_that_were_exiled_this_way() {
    let text = "Exile the top six cards of your library. You may cast up to two sorcery spells with mana value 3 or less from among them without paying their mana costs. Put the exiled cards not cast this way on the bottom of your library in a random order.";
    assert!(compiled("Sorcery", text).is_some());
}

/// A rule about damage and a static change apply to present objects, so they
/// can ask which creatures block which (rule 509.1g).
#[test]
fn a_rule_about_present_objects_reads_the_sides_of_a_block() {
    for text in [
        "Prevent all combat damage that would be dealt to this creature by creatures blocking it.",
        "Creatures blocking or blocked by this creature have lifelink.",
    ] {
        assert!(compiled("Creature — Beast", text).is_some(), "{text}");
    }
    let triggered = "Whenever a creature blocking this creature dies, draw a card.";
    assert!(compiled("Creature — Beast", triggered).is_none());
}

/// Last known information keeps the identity of a permanent, so a trigger
/// can tell the departed source from another object (rules 400.7 and 608.2h).
/// It keeps no side of a block.
#[test]
fn a_departed_permanent_keeps_its_identity() {
    for text in [
        "Whenever another creature you control or a land you control is put into a graveyard from the battlefield, put a +1/+1 counter on target creature you control.",
        "Whenever this creature or another creature is returned to your hand from the battlefield, create a 1/1 white Soldier creature token.",
    ] {
        assert!(compiled("Creature — Advisor", text).is_some(), "{text}");
    }
    let blocking = "Whenever a blocking creature an opponent controls dies, draw a card.";
    assert!(compiled("Creature — Advisor", blocking).is_none());
}

/// A static change of a later layer selects by what is attached to each
/// object, read through the layers before abilities.
/// A change of types cannot, as the attachments are read after it.
#[test]
fn a_static_change_selects_by_what_is_attached() {
    let text = "Other creatures you control that are enchanted by Auras you control have base power and toughness 4/4 and have flying.";
    assert!(compiled("Creature — Archon", text).is_some());
    let types = "Creatures you control that are enchanted by Auras you control are artifacts in addition to their other types.";
    assert!(compiled("Creature — Archon", types).is_none());
}

/// A spell is on the stack as it deals damage, so a rule about its damage can
/// ask what it targets (rule 115.1).
#[test]
fn a_damage_rule_reads_the_targets_of_a_damaging_spell() {
    let text = "Trample\nAs long as you control another creature, prevent all damage that would be dealt to this creature by spells that target it.";
    assert!(compiled("Artifact Creature — Horse", text).is_some());
}

#[test]
fn a_card_from_outside_the_game_can_be_the_one_effect() {
    verified("Put a card you own from outside the game into your hand.");
    assert!(compile("Put two cards you own from outside the game into your hand.").is_none());
}

#[test]
fn a_loop_that_asks_nothing_does_not_stop_a_later_draw() {
    let cost = "{2}, {T}, Sacrifice this artifact:";
    let effect = "Exile any number of target players' graveyards. Draw a card.";
    assert!(compiled("Artifact", &format!("{cost} {effect}")).is_some());
}

#[test]
fn an_optional_choice_of_two_is_offered_only_when_two_exist() {
    let sizes = |chosen: &str| {
        let text = format!(
            "At the beginning of combat on your turn, you may tap {chosen} you control. When you \
             do, you gain 2 life."
        );
        let program = compiled("Creature — Human", &text).expect("program");
        format!("{program:?}").matches("ObjectSetSize").count()
    };
    // "When you do" reads the size of the tapped set for both.
    assert!(sizes("two untapped creatures") > sizes("an untapped creature"));
}

/// A rule and a target hold no computed set, so their predicate asks the
/// objects that are present (rule 608.2h).
#[test]
fn a_rule_compares_with_the_objects_that_are_present() {
    let lowers = |text: &str| compiled("Enchantment", text).is_some();
    assert!(lowers(
        "Spells that share a card type with the top card of a library can't be cast."
    ));
    assert!(lowers(
        "Players can't cast spells with the same name as a nontoken permanent."
    ));
    assert!(lowers(
        "Each creature with the greatest mana value gets +1/+1."
    ));
    // No power is kept for an object that a selector reads inside the layers.
    assert!(!lowers(
        "Each creature with the greatest power has protection from each color."
    ));
}

/// The trigger on an activation names one keyword or one of two, and "this
/// creature's" ability is one of the source.
#[test]
fn a_trigger_watches_the_activation_of_a_named_keyword_ability() {
    use crate::{TriggerActivationKindFilter, TriggerSubject, activation_keyword as keyword};
    for (words, mask, subject) in [
        ("a boast ability", keyword::BOAST, TriggerSubject::Any),
        ("a ninjutsu ability", keyword::NINJUTSU, TriggerSubject::Any),
        (
            "this creature's outlast ability",
            keyword::OUTLAST,
            TriggerSubject::Source,
        ),
        (
            "an eternalize or embalm ability",
            keyword::EMBALM | keyword::ETERNALIZE,
            TriggerSubject::Any,
        ),
    ] {
        let text = format!("Whenever you activate {words}, draw a card.");
        let card = card("Creature — Human", &text).unwrap_or_else(|| panic!("refused: {text}"));
        let trigger = card.abilities[0].spec.trigger.as_ref().expect("trigger");
        assert_eq!(
            trigger.activation_kind_filter,
            TriggerActivationKindFilter::Keyword(mask),
            "{text}"
        );
        assert_eq!(trigger.subject, subject, "{text}");
    }
}

#[test]
fn an_offer_tests_the_richer_conditions_on_the_face() {
    let offered = |values: &str| {
        card(
            "Sorcery",
            &format!(
                "You may cast an instant or sorcery spell with mana value {values} from your \
                 hand without paying its mana cost."
            ),
        )
    };
    assert!(offered("1 or 2").is_some());
    // Values that do not follow each other are no range.
    assert!(offered("1 or 3").is_none());
}

#[test]
fn a_target_card_is_known_by_the_zone_that_it_came_from() {
    verified(
        "Choose target creature card in an opponent's graveyard that was put there from \
         their library this turn. Put it onto the battlefield under your control.",
    );
    // A play permission reads the face of a card and no arrival.
    assert!(
        compiled(
            "Creature",
            "Once during each of your turns, you may play a land or cast a permanent \
             spell from among cards in your graveyard that were put there from your \
             library this turn.",
        )
        .is_none()
    );
}
