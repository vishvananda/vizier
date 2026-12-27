//! Events, turn history and the objects that they name.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn the_owner_of_the_card_that_an_event_moved_is_read() {
    for text in [
        "Whenever a nonblack card is put into a player's graveyard from anywhere, that player \
         loses 1 life.",
        "{1}{U}{B}: Whenever a card is put into an opponent's graveyard from anywhere this turn, \
         that player loses 1 life.",
    ] {
        assert_eq!(
            refusals("Enchantment", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // A card that left a graveyard has no captured successor here.
    let left = refusals(
        "Enchantment",
        "Whenever a card leaves your graveyard, its owner loses 1 life.",
    );
    assert!(
        left.iter()
            .any(|refusal| refusal.contains("the object of this event at its observer")),
        "{left:?}"
    );
}

#[test]
fn explores_and_cycled_cards_are_counted_this_turn() {
    for text in [
        "Draw a card. If a permanent you controlled explored this turn, draw two cards instead.",
        "Draw a card. If you cycled two or more cards this turn, draw two cards instead.",
    ] {
        assert_eq!(refusals("Sorcery", text), Vec::<String>::new(), "{text}");
    }
    // An explore is not kept with the types of its permanent.
    let creature = refusals(
        "Creature — Human",
        "At the beginning of your end step, if a creature you controlled explored this turn, \
         draw a card.",
    );
    assert!(
        creature
            .iter()
            .any(|refusal| refusal.contains("record of this event")),
        "{creature:?}"
    );
}

#[test]
fn a_trigger_whose_event_states_no_value_takes_modes() {
    for event in [
        "Whenever you attack",
        "Whenever this creature deals damage",
        "Whenever one or more cards leave your graveyard",
    ] {
        let text = format!("{event}, choose one —\n• You draw a card.\n• You gain 2 life.");
        assert_eq!(
            refusals("Creature — Human", &text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // A mode can name the player of the hit.
    let named = "Whenever this creature deals damage to a player, choose one —\n• That player \
                 loses 1 life.\n• You gain 1 life.";
    assert_eq!(
        refusals("Creature — Human", named),
        Vec::<String>::new(),
        "{named}"
    );
}

#[test]
fn the_card_of_a_sacrifice_is_read_where_it_went() {
    for text in [
        "Whenever an opponent sacrifices a nontoken permanent, put that card onto the battlefield \
         under your control.",
        "Whenever you sacrifice another nontoken artifact or creature, exile it.",
    ] {
        assert_eq!(
            refusals("Creature — Human", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // An instruction after the move would read the card before the move.
    let after = refusals(
        "Creature — Human",
        "Whenever you sacrifice another creature, exile it. If that creature was a token, put a \
         +1/+1 counter on this creature.",
    );
    assert!(!after.is_empty(), "{after:?}");
}

#[test]
fn a_death_seen_from_the_graveyard_states_no_further_condition() {
    assert_eq!(
        refusals(
            "Creature — Spirit",
            "Whenever a creature you control dies while this card is in your graveyard, you may \
             pay {1}{W}. If you do, return this card from your graveyard to your hand.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_play_from_exile_and_damage_since_the_last_turn_are_recorded() {
    for text in [
        "At the beginning of your end step, if you didn't play a card from exile this turn, draw a \
         card.",
        "At the beginning of your upkeep, if you haven't been dealt combat damage since your last \
         turn, you draw a card and you lose 1 life.",
    ] {
        assert_eq!(
            refusals("Creature — Human", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // No tally keeps the energy that a player paid.
    let energy = refusals(
        "Creature — Human",
        "At the beginning of your end step, if you've paid or lost three or more {E} this turn, \
         draw a card.",
    );
    assert!(!energy.is_empty(), "{energy:?}");
}

#[test]
fn a_gift_and_a_discover_have_observers() {
    for text in [
        "Whenever you give a gift, draw a card.",
        "Whenever you discover, discover again for the same value. This ability triggers only \
         once each turn.",
    ] {
        assert_eq!(
            refusals("Creature — Human", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // No record keeps an investigation or a seek.
    for text in [
        "Whenever you investigate, draw a card.",
        "Whenever you seek one or more cards, draw a card.",
    ] {
        assert!(!refusals("Creature — Human", text).is_empty(), "{text}");
    }
}

#[test]
fn each_event_of_a_trigger_links_its_own_follow_up() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e531", "name": "Two Events",
        "layout": "normal", "mana_cost": "{1}", "type_line": "Creature — Human",
        "power": "1", "toughness": "1", "keywords": [],
        "oracle_text": "When this creature enters or attacks, you may sacrifice an artifact. When \
                        you do, tap target creature.",
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules)
        .1
        .unwrap();
    let groups = |reflexive: bool| {
        card.abilities
            .iter()
            .filter_map(|ability| ability.link)
            .filter(|link| (link.role == vizier_content_magic::REFLEXIVE_LINK_ROLE) == reflexive)
            .map(|link| link.group)
            .gather::<std::collections::BTreeSet<_>>()
    };
    let creators = groups(false);
    assert_eq!(creators.len(), 2, "{creators:?}");
    assert_eq!(creators, groups(true));
}

#[test]
fn when_you_do_reads_an_attach_a_transform_and_a_removal() {
    for (type_line, text) in [
        (
            "Artifact — Equipment",
            "When this Equipment enters, attach it to target creature you control. When you do, \
             draw a card.\nEquip {3}",
        ),
        (
            "Creature — Robot",
            "Whenever you gain life, you may transform this creature. When you do, draw a card.",
        ),
        (
            "Creature — Human",
            "Whenever this creature attacks, choose one —\n• Put a charge counter on it.\n• \
             Remove a charge counter from it. When you do, draw a card.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
    // Nothing reports the values of the cards that a discard moved.
    let discarded = refusals(
        "Sorcery",
        "Draw two cards. Then you may discard two cards. When you do, this spell deals X damage \
         to each creature, where X is the greatest mana value among cards discarded this way.",
    );
    assert!(
        discarded
            .iter()
            .any(|refusal| refusal.contains("reflexive performed result")),
        "{discarded:?}"
    );
}

#[test]
fn a_group_tests_where_one_of_its_members_came_from() {
    let condition = "Whenever one or more other creatures you control enter, if one or more of \
                     them entered from a graveyard or was cast from a graveyard,";
    assert_eq!(
        refusals("Creature — Human", &format!("{condition} draw a card.")),
        Vec::<String>::new()
    );
    // The trigger counts only those members, so a body cannot read them all.
    let reads = refusals("Creature — Human", &format!("{condition} exile them."));
    assert!(
        reads
            .iter()
            .any(|refusal| refusal.contains("objects of a grouped event")),
        "{reads:?}"
    );
}

#[test]
fn a_reflexive_body_reads_the_attacker_and_you() {
    for (type_line, text) in [
        (
            "Creature — Angel",
            "Whenever a creature attacks, you may pay {3}. When you do, put a +1/+1 counter on \
             that creature.",
        ),
        (
            "Artifact — Equipment",
            "Whenever a Samurai or Warrior you control attacks alone, you may pay {1}. When you \
             do, attach this Equipment to it.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_token_attacks_the_opponent_that_another_player_attacked() {
    let condition = "Whenever a player attacks one of your opponents,";
    let text = format!(
        "{condition} that attacking player creates a tapped 1/1 black Zombie creature token \
         that's attacking that opponent."
    );
    assert_eq!(
        refusals("Creature — Human", &text),
        Vec::<String>::new(),
        "{text}"
    );
    // The condition reads the attacked opponent too.
    let conditional = format!(
        "{condition} if that opponent has more life than another of your opponents, that \
         attacking player draws a card."
    );
    assert_eq!(
        refusals("Creature — Human", &conditional),
        Vec::<String>::new(),
        "{conditional}"
    );
}

#[test]
fn a_tap_and_an_arrival_test_the_counters_of_the_source() {
    for text in [
        "Whenever this creature becomes tapped while it has a -1/-1 counter on it, remove a \
         -1/-1 counter from it.",
        "Whenever one or more permanent cards are put into your graveyard from anywhere while \
         this creature has a -1/-1 counter on it, remove a -1/-1 counter from this creature.",
    ] {
        assert_eq!(
            refusals("Creature — Elf", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

#[test]
fn a_granted_trigger_of_two_events_is_an_ability_for_each() {
    for text in [
        "Creatures you control have \"When this creature enters or leaves the battlefield, draw \
         a card.\"",
        "Creatures you control have \"Whenever this creature deals combat damage to a player or \
         planeswalker, draw a card.\"",
    ] {
        assert_eq!(
            refusals("Enchantment", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

#[test]
fn a_granted_trigger_of_two_events_keeps_its_use_limit_refused() {
    for body in [
        "draw a card. This ability triggers only once each turn.",
        "you may draw a card. Do this only once each turn.",
    ] {
        let text = format!(
            "Creatures you control have trample and \"Whenever this creature attacks or blocks, \
             {body}\""
        );
        assert!(!refusals("Enchantment", &text).is_empty(), "{text}");
    }
}

#[test]
fn a_duration_ends_at_a_later_act_of_any_player() {
    for (type_line, text) in [
        (
            "Creature — Human",
            "{1}{W}, {T}: Target creature becomes an enchantment and loses all abilities until a \
             player casts a creature spell.",
        ),
        (
            "Plane — Ravnica",
            "Whenever chaos ensues, creatures can't attack you until a player planeswalks.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
    // A copy layer is not removed by such an end.
    let copy = refusals(
        "Creature — Human",
        "{1}{W}, {T}: Target creature becomes a copy of another target creature until a player \
         planeswalks.",
    );
    assert!(
        copy.iter()
            .any(|refusal| refusal.contains("conditional copy duration")),
        "{copy:?}"
    );
}

#[test]
fn an_observer_reads_the_spell_or_ability_that_causes_its_event() {
    for text in [
        "Whenever a spell or ability an opponent controls causes a land to be put into your \
         graveyard from the battlefield, return that card to the battlefield.",
        "Whenever a white instant or sorcery spell causes you to gain life, draw a card.",
    ] {
        assert_eq!(
            refusals("Enchantment", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

#[test]
fn a_shuffle_that_a_spell_or_ability_causes_is_each_shuffle() {
    let text = "Whenever a spell or ability causes a player to shuffle their library, this \
                artifact deals 2 damage to that player.";
    assert_eq!(refusals("Artifact", text), Vec::<String>::new());
    // The observer cannot compare the player with the controller of the cause.
    let text = "Whenever a spell or ability causes its controller to shuffle their library, that \
                player puts a card from their hand on top of their library.";
    let refused = refusals("Enchantment", text);
    assert!(
        refused
            .iter()
            .any(|refusal| refusal.contains("cause of an event at observation")),
        "{refused:?}"
    );
}

#[test]
fn a_delayed_trigger_asks_whether_its_cards_stayed() {
    let text = "Exile the top three cards of your library. You may play those cards this turn. \
                At the beginning of the next end step, if any of those cards remain exiled, \
                put them into your graveyard, then create a 0/1 colorless Eldrazi Spawn creature \
                token for each card put into your graveyard this way. Those tokens have \
                \"Sacrifice this token: Add {C}.\"";
    assert_eq!(refusals("Sorcery", text), Vec::<String>::new(), "{text}");
    // A card in a hand is hidden from the view of another player.
    let hand = "Choose one —\n• Seek a Kithkin card. At the beginning of the next end step, \
                if that card is in your hand, exile it.\n• Creature cards in your hand \
                perpetually get +1/+1.";
    assert!(!refusals("Sorcery", hand).is_empty(), "{hand}");
}

#[test]
fn a_change_of_control_is_tested_beside_other_unnamed_instructions() {
    use vizier_rules::Operation as O;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e532", "name": "Given Away",
        "layout": "normal", "mana_cost": "{1}", "type_line": "Creature — Human",
        "power": "1", "toughness": "1", "keywords": [],
        "oracle_text": "{T}: You gain 1 life. Draw a card. Target opponent gains control of \
                        this creature. When they do, you draw two cards.",
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules)
        .1
        .unwrap();
    let operations = &card.abilities[0].program.operations;
    let condition = operations
        .iter()
        .find_map(|operation| {
            if let O::If { condition, .. } = operation {
                Some(*condition)
            } else {
                None
            }
        })
        .expect("the trigger is created under a test");
    let count = operations
        .iter()
        .find_map(|operation| {
            if let O::CompareInt { out, left, .. } = operation
                && *out == condition
            {
                Some(*left)
            } else {
                None
            }
        })
        .expect("the test compares a count");
    let mut set = operations
        .iter()
        .find_map(|operation| {
            if let O::Query { out, inputs, .. } = operation
                && *out == count
            {
                inputs.first().copied()
            } else {
                None
            }
        })
        .expect("the count is the size of a set");
    // The set narrows the battlefield to this creature under its new controller.
    let mut tests = Vec::new();
    for operation in operations.iter().rev() {
        if let O::SelectMatching {
            out,
            objects,
            predicate,
            ..
        } = operation
            && *out == set
        {
            tests.push(format!("{predicate:?}"));
            set = *objects;
        }
    }
    assert!(
        ["SameObject", "ControlledBy"]
            .iter()
            .all(|name| tests.iter().any(|test| test.contains(name))),
        "{tests:?}"
    );
}

#[test]
fn excess_damage_to_the_permanents_of_opponents_is_read() {
    let text = "At the beginning of your end step, if a creature or planeswalker an opponent \
                controlled was dealt excess damage this turn, create a 4/4 red Dragon creature \
                token with flying.";
    assert_eq!(
        refusals("Creature — Human", text),
        Vec::<String>::new(),
        "{text}"
    );
    // The record counts creatures and planeswalkers, and no other type.
    let artifact = refusals(
        "Creature — Human",
        "At the beginning of your end step, if an artifact an opponent controlled was dealt \
         excess damage this turn, draw a card.",
    );
    assert!(!artifact.is_empty());
}

#[test]
fn a_reflexive_trigger_of_excess_damage_reads_the_amount() {
    let text = "Node Probe deals 7 damage to target creature or planeswalker. When it deals \
                excess damage this way, destroy target artifact or enchantment an opponent \
                controls with mana value less than or equal to that amount of excess damage.";
    assert_eq!(refusals("Instant", text), Vec::<String>::new(), "{text}");
}

#[test]
fn an_attack_in_their_last_turn_is_the_attackers_own_turn() {
    let text = "At the beginning of each opponent's upkeep, if that player attacked you during \
                their last turn, you gain 1 life.";
    assert_eq!(
        refusals("Enchantment", text),
        Vec::<String>::new(),
        "{text}"
    );
}

#[test]
fn the_creatures_that_convoked_the_source_are_read() {
    for text in [
        "Convoke\nWhen this creature enters, put a +1/+1 counter on each creature that convoked it.",
        "Convoke\nThis creature enters with two +1/+1 counters on it for each creature that \
         convoked it.",
    ] {
        assert_eq!(
            refusals("Creature — Human", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // The record is of the spell that the source is or was.
    let other = refusals(
        "Creature — Human",
        "Whenever another creature enters, put a +1/+1 counter on each creature that convoked it.",
    );
    assert!(!other.is_empty());
}

#[test]
fn a_damage_watch_tests_a_condition_that_names_nothing_of_the_damage() {
    let delirium = "Delirium \u{2014} Whenever a source you control deals noncombat damage to an \
                    opponent, if there are four or more card types among cards in your \
                    graveyard, this creature deals that amount of damage to target creature \
                    that player controls.";
    assert_eq!(
        refusals("Creature \u{2014} Nightmare", delirium),
        Vec::<String>::new()
    );
    // The excess damage of the creature is a record of the turn.
    let damaged = refusals(
        "Creature \u{2014} Human",
        "Whenever this creature deals damage to a creature, if that creature was dealt excess \
         damage this turn, draw a card.",
    );
    assert_eq!(damaged, Vec::<String>::new());
}

#[test]
fn a_watcher_of_deaths_can_follow_damage_of_its_own_resolution() {
    let text = "Target creature you control deals damage equal to its power to each other \
                creature. Until end of turn, whenever a creature you control dies, you gain 1 \
                life.";
    assert_eq!(refusals("Sorcery", text), Vec::<String>::new(), "{text}");
    // A creature that left before the watcher existed would be missed.
    let destroyed = refusals(
        "Sorcery",
        "Destroy target creature. Until end of turn, whenever a creature you control dies, you \
         gain 1 life.",
    );
    assert!(!destroyed.is_empty());
}

#[test]
fn a_block_and_an_attack_of_this_combat_are_read() {
    for (type_line, text) in [
        (
            "Instant",
            "Destroy target blocking creature. Creatures that were blocked by that creature this \
             combat gain trample until end of turn.",
        ),
        (
            "Creature — Wall",
            "When this creature dies during combat, it deals 6 damage to each creature it blocked \
             this combat.",
        ),
        (
            "Creature — Fish Pirate",
            "Whenever you attack, if a Pirate and a Vehicle attacked this combat, draw three \
             cards, then discard two cards.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
    // Whom a creature attacked in this combat has no record.
    let attacked_you = refusals(
        "Creature — Angel Soldier",
        "Flying\nWhenever you attack with two or more creatures, draw a card.\nWhenever another \
         player attacks with two or more creatures, they draw a card if none of those creatures \
         attacked you.",
    );
    assert!(
        attacked_you
            .iter()
            .any(|refusal| refusal.contains("history of a combat or of the game")),
        "{attacked_you:?}"
    );
}

#[test]
fn an_act_of_this_turn_or_the_turn_before_is_read() {
    for (type_line, text) in [
        (
            "Creature — Zombie Horror",
            "At the beginning of each end step, draw a card if you've cast a spell from a \
             graveyard or activated an ability of a card in a graveyard this turn.",
        ),
        (
            "Legendary Creature — Spider Human Hero",
            "At the beginning of your end step, if you've played a land or cast a spell this turn \
             from anywhere other than your hand, this creature deals damage equal to its \
             power to any target.",
        ),
        (
            "Legendary Creature — Elemental",
            "At the beginning of each end step, if you faced a dilemma this turn, target opponent \
             exiles cards from the top of their library until they exile a nonland card. You may \
             cast that card without paying its mana cost. (You face a dilemma as you choose one \
             or more modes for a spell or ability.)",
        ),
        (
            "Ongoing Scheme",
            "At the beginning of your upkeep, if you drew a card last turn, abandon this scheme.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn an_equipped_creature_becoming_blocked_by_a_creature_is_read() {
    for text in [
        "Whenever equipped creature becomes blocked by a creature, you may draw two cards.",
        "Whenever equipped creature becomes blocked by one or more colorless creatures, it \
         gains deathtouch until end of turn. (Any amount of damage it deals to a creature is \
         enough to destroy it.)",
    ] {
        assert_eq!(
            refusals("Artifact — Equipment", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // A creature is attached to nothing, so it has no equipped creature.
    let unattached = refusals(
        "Creature — Dragon",
        "Whenever equipped creature becomes blocked by one or more colorless creatures, you \
         draw a card.",
    );
    assert!(!unattached.is_empty());
}

#[test]
fn an_attacker_beside_a_counted_group_is_read() {
    for (type_line, text) in [
        (
            "Artifact — Equipment",
            "Whenever equipped creature and at least one other creature attack, draw a card.",
        ),
        (
            "Legendary Creature — Zombie",
            "Whenever this creature and at least two Zombies attack, this creature gains \
             indestructible until end of turn.",
        ),
        (
            "Legendary Creature — Robot",
            "Whenever this creature and at least one Human attack, draw a card.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
    // A creature has no equipped creature.
    let unattached = refusals(
        "Creature — Human",
        "Whenever equipped creature and at least one other creature attack, draw a card.",
    );
    assert!(!unattached.is_empty());
}

/// "A player mills one or more creature cards" is one occurrence for each
/// player; "one or more creature cards are milled" is one for all of them.
/// The first tree has no printed form that the grammar reads yet.
#[test]
fn a_mill_by_each_player_is_told_from_a_mill_by_all() {
    use super::context::Lowering;
    use super::trigger::lower_event;
    use crate::ZoneChangeReasonFilter;
    use oracle_ir_grammar::model::{ir, mtg_types::CardType};

    let mill = |event| ir::EventSpec::Player {
        event,
        players: ir::PlayerSet::All,
        objects: Some(ir::ObjectFilter::CardType(CardType::Creature)),
    };
    let grouped = ir::EventSpec::Batch {
        event: Box::new(mill(ir::PlayerEvent::MillsCard)),
        per: ir::BatchPer::Whole,
        count: None,
        including: None,
    };
    for (event, reason) in [
        (
            mill(ir::PlayerEvent::Mills),
            ZoneChangeReasonFilter::MillByEachPlayer,
        ),
        (grouped, ZoneChangeReasonFilter::Mill),
    ] {
        let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
        assert_eq!(trigger.spec.zone_change_reason, reason, "{event:?}");
    }
}

#[test]
fn a_card_that_was_milled_this_turn_is_selected() {
    for kind in ["creature", "land"] {
        let text = format!(
            "{{T}}: Put target {kind} card in a graveyard that was milled this turn onto the \
             battlefield under your control."
        );
        assert_eq!(
            refusals("Artifact Creature — Mutant", &text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // A play permission reads the face of a card and no fact of the turn.
    let permitted = refusals(
        "Artifact Creature — Mutant",
        "Once during each of your turns, you may cast a spell from among cards in your graveyard \
         that were milled this turn.",
    );
    assert!(!permitted.is_empty());
}

#[test]
fn a_card_exiled_from_the_hand_may_be_cast_and_ends_its_grant_then() {
    let text = "{2}, Exile this card from your hand: Target land gains \"{T}: Add {U}, {B}, or \
                {R}\" until this card is cast from exile. You may cast this card for as long as it \
                remains exiled.";
    assert_eq!(
        refusals(
            "Creature — Vampire Rogue",
            &format!(
                "When this creature enters, it deals 2 damage to each opponent and you scry 2.\n\
                 {text}"
            )
        ),
        Vec::<String>::new()
    );
}

#[test]
fn the_attacking_player_is_named_behind_an_intervening_if() {
    assert_eq!(
        refusals(
            "Enchantment",
            "Whenever a player attacks, if one or more players being attacked are poisoned, the \
             attacking player draws a card."
        ),
        Vec::<String>::new()
    );
    // The condition itself reads the attacking player too.
    assert_eq!(
        refusals(
            "Enchantment",
            "Whenever a player attacks, if they aren't attacking you, that player draws a card."
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_mode_of_a_cast_trigger_reads_the_cast_spell() {
    assert_eq!(
        refusals(
            "Creature",
            "Whenever you cast an instant or sorcery spell, choose one —\n• That spell gains \
             deathtouch and lifelink.\n• Draw a card."
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_cast_other_than_the_first_of_a_turn_triggers() {
    assert_eq!(
        refusals(
            "Creature",
            "Whenever you cast a spell other than your first spell each turn, put a +1/+1 counter \
             on this creature."
        ),
        Vec::<String>::new()
    );
}

#[test]
fn the_first_other_card_that_is_cycled_in_a_turn_triggers() {
    assert_eq!(
        refusals(
            "Creature",
            "Whenever you cycle another card for the first time each turn, create a 1/1 white \
             Human Soldier creature token."
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_copied_spell_is_observed_without_a_cast() {
    for text in [
        "Whenever you copy an instant spell, put a +1/+1 counter on Node Probe.",
        "Whenever an opponent casts or copies an instant or sorcery spell, they lose 1 life.",
        "Whenever an opponent copies a spell, that player loses 1 life.",
    ] {
        assert_eq!(refusals("Creature", text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn each_recipient_kind_of_a_damage_event_supplies_its_amount() {
    for text in [
        "Whenever this creature deals damage to a creature or opponent, this creature deals \
         that much damage to you.",
        "Whenever this creature deals combat damage to a player or planeswalker, create that \
         many Treasure tokens.",
    ] {
        assert_eq!(refusals("Creature", text), Vec::<String>::new(), "{text}");
    }
}
