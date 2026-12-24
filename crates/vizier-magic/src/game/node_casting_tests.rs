//! Node-lowered casting rules and mechanics: a cost reduction applies as a
//! spell is cast (rule 601.2f), and unearth returns a card from its owner's
//! graveyard and exiles it at the next end step (rule 702.84a).

use super::node_spell_sequence_tests::{OPPONENT, PLAYER, count};
use super::test_support::{
    BEARS, CARDS, Driver, engine_with_cardpack_and_opening, move_to_zone, node_fixture_pack,
    object_in, oracle_fixture_pack,
};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::{CheckedI64, MatchId, ObjectId};

const SPELL: &str = "00000000-0000-4000-8000-00000000a201";

/// A game in the first player's main phase whose deck holds only one card
/// with `type_line`, `cost` and `text`.
fn game(seed: u8, type_line: &str, cost: &str, text: &str) -> (MagicEngine, Driver) {
    let mut card = serde_json::json!({
        "oracle_id": SPELL, "name": "Casting Probe", "layout": "normal",
        "mana_cost": cost, "type_line": type_line, "oracle_text": text, "keywords": [],
    });
    if type_line.starts_with("Creature") {
        card["power"] = "2".into();
        card["toughness"] = "2".into();
        if text.starts_with("Unearth") {
            card["keywords"] = serde_json::json!(["Unearth"]);
        }
    }
    let bears = CARDS
        .lines()
        .find(|line| line.contains(BEARS))
        .expect("bears");
    let pack = oracle_fixture_pack(&format!("{card}\n{bears}"));
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([seed; 16]), pack, &[SPELL; 40], &[BEARS; 40], 1);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

/// Put the opponent's bears onto the battlefield, tapped or not.
fn bears_on_the_battlefield(engine: &mut MagicEngine, tapped: bool) -> ObjectId {
    let bears = object_in(engine, Some(OPPONENT), ZoneKind::Hand, BEARS);
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        engine,
        bears,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: OPPONENT,
            controlled_since: timestamp,
            tapped,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        7,
    );
    object_in(engine, None, ZoneKind::Battlefield, BEARS)
}

/// A spell that costs less if it targets a tapped creature is cast for
/// nothing at a tapped creature, and cannot be cast for nothing at an
/// untapped one (rule 601.2f).
#[test]
fn a_tapped_target_reduces_the_cost_of_the_spell() {
    let text = "This spell costs {1} less to cast if it targets a tapped creature.\nDestroy target creature.";
    let (mut engine, mut driver) = game(1, "Instant", "{1}", text);
    let bears = bears_on_the_battlefield(&mut engine, true);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bears));
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard + 1);

    let (mut engine, mut driver) = game(2, "Instant", "{1}", text);
    let bears = bears_on_the_battlefield(&mut engine, false);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let command = MagicCommand::CastSpell { object: spell };
    let outcome = driver.submit(&mut engine, PLAYER, command, String::new());
    let rejected = match outcome {
        MagicOutcome::Suspended(decision) => {
            let choice = decision
                .choose_single(Target::Object(bears))
                .expect("legal target");
            driver.next_command += 1;
            matches!(
                driver.submit(&mut engine, PLAYER, choice, String::new()),
                MagicOutcome::Rejected(_)
            )
        }
        MagicOutcome::Rejected(_) => true,
        other => panic!("{other:?}"),
    };
    assert!(rejected, "the untapped target leaves the full cost unpaid");
}

/// Unearth: the card returns from its owner's graveyard to the battlefield
/// and is exiled at the next end step.
#[test]
fn unearth_returns_the_card_and_exiles_it_at_end_of_turn() {
    let (mut engine, mut driver) = game(3, "Creature — Beast", "{9}", "Unearth {0}");
    let card = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    move_to_zone(
        &mut engine,
        card,
        ZoneKind::Graveyard,
        Some(PLAYER),
        ObjectRole::ZoneCard,
        900,
    );
    let card = object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, SPELL);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: card,
            ability_ordinal: 0,
        },
    };
    driver.commit(&mut engine, PLAYER, command);
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), 0);
    assert!(
        !engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
}

/// A one-card fixture line.
fn line(type_line: &str, cost: &str, text: &str, keywords: &[&str]) -> String {
    let mut card = serde_json::json!({
        "oracle_id": SPELL, "name": "Casting Probe", "layout": "normal",
        "mana_cost": cost, "type_line": type_line, "oracle_text": text,
        "keywords": keywords,
    });
    if type_line.starts_with("Creature") {
        card["power"] = "2".into();
        card["toughness"] = "2".into();
    }
    card.to_string()
}

/// A card with the text of an existing in-play scenario lowers through
/// nodes, and the scenario (when a function runs it) plays it.
macro_rules! node_card {
    ($name:ident, $line:expr $(, $scenario:path)?) => {
        #[test]
        fn $name() {
            node_fixture_pack(&$line);
            $($scenario();)?
        }
    };
}

// Each test below proves that the card the existing scenario plays lowers
// through nodes, and runs that scenario (it loads the same text).

#[test]
fn dash_gives_haste_and_returns_the_card_at_end_of_turn() {
    node_fixture_pack(super::dash_tests::SOURCE);
    super::dash_tests::cost_election_checkpoint_haste_and_delayed_return();
}

#[test]
fn blitz_gives_haste_sacrifices_and_draws() {
    node_fixture_pack(super::blitz_tests::SOURCE);
    super::blitz_tests::cost_election_checkpoint_haste_sacrifice_and_death_draw();
}

#[test]
fn warp_exiles_at_end_of_turn_and_allows_a_later_cast() {
    node_fixture_pack(super::warp_tests::SOURCE);
    super::warp_tests::cost_election_checkpoint_delayed_exile_and_later_normal_cast();
}

#[test]
fn ninjutsu_swaps_with_an_unblocked_attacker() {
    node_fixture_pack(super::ninjutsu::tests::SOURCE);
    super::ninjutsu::tests::assert_ninjutsu_regressions();
}

#[test]
fn evoke_sacrifices_on_entry() {
    node_fixture_pack(super::evoke_tests::SOURCE);
}

#[test]
fn rebound_casts_the_spell_again_at_the_next_upkeep() {
    node_fixture_pack(super::rebound_tests::SOURCE);
    super::rebound_tests::replacement_requires_hand_origin_and_an_actual_cast();
    super::rebound_tests::successful_resolution_arms_one_trigger_for_exact_exile_successor();
}

#[test]
fn surge_unlocks_the_cost_after_a_friendly_cast() {
    node_fixture_pack(super::surge::tests::SOURCE);
    super::surge::tests::friendly_casts_unlock_cost_but_opponents_and_previous_turn_do_not();
}

node_card!(
    cascade_card_lowers,
    line("Creature — Bear", "{4}", "Cascade", &["Cascade"])
);
node_card!(
    madness_card_lowers,
    line(
        "Instant",
        "{5}",
        "Counter target spell.\nMadness {0}",
        &["Madness"]
    ),
    super::madness_foundation_tests::madness_target_choice_preserves_caster_after_checkpoint
);
node_card!(
    miracle_card_lowers,
    line("Creature", "{5}", "Miracle {0}", &["Miracle"]),
    super::miracle_tests::first_draw_pauses_before_later_cards_and_casts_only_from_the_trigger
);
node_card!(
    morph_card_lowers,
    line("Creature — Beast", "{7}", "Morph {U}", &["Morph"]),
    super::morph::tests::assert_only_the_printed_morph_ability_is_a_morph_action
);
node_card!(
    megamorph_card_lowers,
    line(
        "Creature — Beast",
        "{7}",
        "Reach\nMegamorph {2}{G}",
        &["Reach", "Megamorph"]
    ),
    super::megamorph_tests::counter_is_atomic_and_special_action_replays
);
node_card!(
    disguise_card_lowers,
    line(
        "Creature — Beast",
        "{7}",
        "Flying\nDisguise {2}{G}",
        &["Flying", "Disguise"]
    ),
    super::disguise::tests::disguise_profile_and_special_actions_share_morph_owner
);
node_card!(
    plot_card_lowers,
    line("Creature — Beast", "{7}{U}", "Plot {3}{U}", &["Plot"]),
    super::plot_tests::plot_is_a_special_action_and_permission_is_turn_owner_and_incarnation_bound
);
node_card!(
    storm_card_lowers,
    line("Instant", "{0}", "Storm\nYou gain 3 life.", &["Storm"])
);
