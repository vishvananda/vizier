//! Node-lowering tests for resolution choices.

use super::tests::audit;

/// A resolution can choose a card type, a permanent type, or a listed subset
/// of card types and read that answer in a later filter (rules 205.2a, 300.1,
/// and 608.2d). A single listed type or a non-card-type option still refuses.
#[test]
fn card_type_choice_lowers_for_all_permanent_and_listed_domains() {
    for (type_line, text) in [
        (
            "Instant",
            "Choose a card type. Target opponent reveals their hand. This spell deals 3 damage to that player for each card of the chosen type revealed this way.",
        ),
        (
            "Sorcery",
            "Choose a permanent type. Return all cards of the chosen type from your graveyard to your hand.",
        ),
        (
            "Instant",
            "Choose artifact, creature, or land. Tap all untapped permanents of the chosen type target player controls, or untap all tapped permanents of that type that player controls.",
        ),
        (
            "Sorcery",
            "Choose creature or land. Reveal the top four cards of your library. Put all cards of the chosen type revealed this way into your hand and the rest into your graveyard.",
        ),
        (
            "Instant",
            "Choose a card type, then reveal the top four cards of your library. Put all cards of the chosen type revealed this way into your hand and the rest into your graveyard.",
        ),
    ] {
        let abilities = audit(type_line, text);
        let refusals: Vec<_> = abilities
            .iter()
            .flat_map(|ability| &ability.refusals)
            .collect();
        assert!(refusals.is_empty(), "{text}: {refusals:?}");
    }
    let text =
        "Choose a card type. Return all cards of the chosen type from your graveyard to your hand.";
    let abilities = audit("Sorcery", text);
    assert!(
        abilities.iter().all(|ability| ability.refusals.is_empty()),
        "{text}: {abilities:?}"
    );
    // Protection from a chosen card type still needs a continuous-effect capture.
    let refused = audit(
        "Legendary Creature — Halfling Soldier",
        "{T}: Another target creature you control gains protection from the card type of your choice until end of turn.",
    );
    assert!(
        refused
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| format!("{refusal:?}").contains("card type chosen by a resolution")),
        "{refused:?}"
    );
}

/// Discover accepts a computed limit, also after other effects of the same
/// resolution (rules 608.2c and 701.57a).
#[test]
fn computed_discover_limit_lowers_after_other_effects() {
    for (types, text) in [
        (
            "Enchantment",
            "Whenever you cast a creature spell with power 5 or greater, discover X, where X is that spell's mana value.",
        ),
        (
            "Instant",
            "The owner of target artifact or creature with mana value 1 or greater shuffles it into their library. Then that player discovers X, where X is its mana value.",
        ),
    ] {
        let abilities = audit(types, text);
        assert!(
            abilities.iter().all(|ability| ability.refusals.is_empty()),
            "{text}: {abilities:?}"
        );
    }
}

/// No card shows that a sequence goes on after the found card is cast.
#[test]
fn an_effect_after_a_discover_is_refused() {
    for text in [
        "Discover 3. You gain 2 life.",
        "Discover 3, then draw a card.",
    ] {
        let abilities = audit("Sorcery", text);
        assert!(
            abilities
                .iter()
                .flat_map(|ability| &ability.refusals)
                .any(|refusal| format!("{refusal:?}").contains("effect after a discover")),
            "{text}: {abilities:?}"
        );
    }
}

/// Token copy creation iterates over multi-player sets with `each_player`
/// after reading the copied object and entry flags once (rules 101.4, 608.2h,
/// and 707.2).
#[test]
fn token_copy_creation_accepts_multi_player_sets() {
    let fractured = audit(
        "Sorcery",
        "Exile target permanent. Each player other than its controller creates a token that's a copy of it.",
    );
    assert!(
        fractured.iter().all(|ability| ability.refusals.is_empty()),
        "{fractured:?}"
    );
    let refused = audit(
        "Sorcery",
        "Exile target creature. Each player creates a token that's a copy of a creature they control.",
    );
    assert!(
        refused.iter().any(|ability| !ability.refusals.is_empty()),
        "{refused:?}"
    );
}

/// A mandatory fixed-count cost tests that all `count` candidates exist and
/// selects them together (rules 118.3 and 118.12). A batch of discarded cards
/// that is not recorded still refuses.
#[test]
fn mandatory_fixed_count_move_cost_lowers() {
    let egon = audit(
        "Legendary Creature — God",
        "At the beginning of your upkeep, exile two cards from your graveyard. If you can't, sacrifice this creature and draw a card.",
    );
    assert!(
        egon.iter().all(|ability| ability.refusals.is_empty()),
        "{egon:?}"
    );
    let refused = audit(
        "Creature",
        "Whenever you discard one or more nonland cards, you may exile one of them from your graveyard. If you do, you may cast it this turn.",
    );
    assert!(
        refused
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| format!("{refusal:?}").contains("a payment that moves these objects")),
        "{refused:?}"
    );
}

/// A bounded resolution number choice lowers through `NumberRangeOptions` and
/// feeds both filters and sacrifice counts (rule 608.2d). An unbounded number
/// choice still refuses.
#[test]
fn bounded_number_choice_lowers_for_filters_and_sacrifice() {
    for text in [
        "Choose a number between 0 and 10. Destroy all creatures with power greater than or equal to the chosen number.",
        "Choose a number between 0 and 13. Each player sacrifices that many creatures of their choice.",
    ] {
        let abilities = audit("Sorcery", text);
        assert!(
            abilities.iter().all(|ability| ability.refusals.is_empty()),
            "{text}: {abilities:?}"
        );
    }
    let refused = audit(
        "Sorcery",
        "Choose a number. Destroy all artifacts and creatures with mana value equal to that number. Then target player reveals their hand and discards all nonland cards with mana value equal to the number.",
    );
    assert!(
        refused
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| format!("{refusal:?}").contains("number choice during a resolution")),
        "{refused:?}"
    );
}

/// Resolution choices and `TurnFaceUp` accept `EventSubject` when testing
/// whether each option can be carried out on the triggering permanent (rules
/// 608.2d and 708.6).
#[test]
fn event_subject_possibility_and_turn_face_up_lower() {
    let staff_room = audit(
        "Enchantment — Room",
        "Whenever a creature you control deals combat damage to a player, turn that creature face up or put a +1/+1 counter on it.",
    );
    assert!(
        staff_room.iter().all(|ability| ability.refusals.is_empty()),
        "{staff_room:?}"
    );
}

/// `PlayersObjectSelection` changes no state and cannot discard a card, so a
/// discard receipt created after it still exposes each player's share of the
/// discarded cards (rules 101.4 and 701.9a).
#[test]
fn players_object_selection_does_not_block_discard_share_receipt() {
    use vizier_rules::{ActionKind, Operation, Register, ValueType};
    let select = Operation::ApplyAction {
        kind: ActionKind::PlayersObjectSelection,
        inputs: vec![
            Register::new(0, ValueType::Player),
            Register::new(1, ValueType::Int),
            Register::new(2, ValueType::ObjectSet),
            Register::new(3, ValueType::Int),
            Register::new(4, ValueType::Int),
            Register::new(5, ValueType::Int),
        ],
        continuation_slot: Some(0),
        item_bound: 1,
    };
    assert!(super::receipt::cannot_discard(&select));
    let strongarm = audit(
        "Sorcery",
        "Each player discards a card. Then each player who didn't discard a creature card this way loses 4 life.",
    );
    assert!(
        !strongarm
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| format!("{refusal:?}").contains("share of one player in this action")),
        "{strongarm:?}"
    );
}

#[test]
fn modal_death_trigger_lowers_joint_opponent_discard_mode() {
    let text = "When this creature dies, choose one —\n\
• Each opponent discards two cards and loses 2 life.\n\
• Put target non-Dragon creature card from a graveyard onto the battlefield under your control. You lose 2 life.";
    let abilities = audit("Creature", text);
    assert!(
        abilities.iter().all(|ability| ability.refusals.is_empty()),
        "{abilities:?}"
    );
}

#[test]
fn resolution_sacrifice_admits_multiple_single_targets() {
    let text = "Whenever this creature attacks and isn't blocked, you may sacrifice it. If you do, destroy target creature and target land.";
    let abilities = audit("Creature", text);
    assert!(
        abilities.iter().all(|ability| ability.refusals.is_empty()),
        "{abilities:?}"
    );
}

#[test]
fn joint_opponent_discard_accepts_computed_count() {
    let text = "When this creature enters, for each {B}{B} spent to cast it, each opponent discards a card.";
    let abilities = audit("Creature", text);
    assert!(
        abilities.iter().all(|ability| ability.refusals.is_empty()),
        "{abilities:?}"
    );
}

/// Resolution player choices with a narrowed player set gather matching
/// players into `PlayerSubset` instead of refusing (rule 608.2d).
#[test]
fn narrowed_player_choice_lowers_with_player_subset() {
    for (type_line, text) in [
        (
            "Creature — Pegasus",
            "When this creature leaves the battlefield, choose an opponent who controls more lands than you. Search your library for a number of Plains cards equal to the difference, reveal those cards, put one of them onto the battlefield tapped and the rest into your hand, then shuffle.",
        ),
        (
            "Creature — Time Lord Rogue",
            "Whenever a nontoken artifact creature you control dies, you may exile it. If you do, choose an opponent with the most life among your opponents. That player faces a villainous choice — They lose 4 life, or you create a token that's a copy of that card.",
        ),
        (
            "Scheme",
            "At the beginning of your end step, put a doom counter on this scheme, then this scheme deals damage equal to the number of doom counters on it to the opponent with the highest life total among your opponents. If two or more players are tied for highest life total, you choose one.",
        ),
    ] {
        let abilities = audit(type_line, text);
        assert!(
            abilities.iter().all(|ability| ability.refusals.is_empty()),
            "{text}: {abilities:?}"
        );
    }
    let refused = audit(
        "Scheme",
        "When you set this scheme in motion, target opponent chooses a player. Until your next turn, only you and the chosen player can cast spells and attack with creatures.",
    );
    assert!(
        refused
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| format!("{refusal:?}")
                .contains("value choice that another player makes or that leaves out values")),
        "{refused:?}"
    );
}

/// Triggered player loops of `LoseGame` batch simultaneously (rules 104.3e and
/// 104.4b). Spell-resolution `LoseGame` batches remain refused because
/// `ActionKind::LoseGame` is contracted for triggers alone.
#[test]
fn triggered_player_loop_batches_lose_game() {
    let text = "At the beginning of your upkeep, choose one —\n\
• Each player with exactly 13 life loses the game, then each player gains 1 life.\n\
• Each player with exactly 13 life loses the game, then each player loses 1 life.";
    let abilities = audit("Enchantment", text);
    assert!(
        abilities.iter().all(|ability| ability.refusals.is_empty()),
        "{abilities:?}"
    );
    let refused = audit(
        "Sorcery",
        "Each player with exactly 13 life loses the game.",
    );
    assert!(
        refused
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| format!("{refusal:?}")
                .contains("one batch of this action over several players")),
        "{refused:?}"
    );
}

/// Rules 608.2d and 109.4: the controller of the target chooses the color.
#[test]
fn the_controller_of_the_target_may_choose_the_color() {
    let text = "{2}: Target creature gains protection from the color of its \
                controller's choice until end of turn.";
    let abilities = audit("Creature", text);
    assert!(
        abilities.iter().all(|ability| ability.refusals.is_empty()),
        "{abilities:?}"
    );
    let rows = format!("{abilities:?}");
    assert!(rows.contains("TargetController"), "{rows}");
}
