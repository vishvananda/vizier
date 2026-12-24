//! A node-lowered spell's instructions act in order: a later instruction
//! sees what an earlier one did (rule 608.2c).

use super::test_support::{
    BEARS, CARDS, Driver, engine_with_cardpack_and_opening, move_to_zone, object_in,
};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use crate::{MagicCommand, MagicEngine, Target};
use vizier_core::{CheckedI64, MatchId, PlayerId};

pub(super) const PLAYER: PlayerId = PlayerId(1);
pub(super) const OPPONENT: PlayerId = PlayerId(2);
pub(super) const SPELL: &str = "00000000-0000-4000-8000-00000000a001";

/// A game in the first player's main phase. The first player's deck holds
/// only one free sorcery with `text`; the second player's holds bears.
pub(super) fn game(text: &str, opening_hand: usize) -> (MagicEngine, Driver) {
    let spell = serde_json::json!({
        "oracle_id": SPELL,
        "name": "Sequence Probe",
        "layout": "normal",
        "mana_cost": "{0}",
        "type_line": "Sorcery",
        "oracle_text": text,
        "keywords": [],
    })
    .to_string();
    let bears = CARDS
        .lines()
        .find(|line| line.contains(BEARS))
        .expect("bears");
    let pack = super::test_support::node_fixture_pack(&format!("{spell}\n{bears}"));
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"node-sequence-01"),
        pack,
        &[SPELL; 40],
        &[BEARS; 40],
        opening_hand,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

pub(super) fn count(engine: &MagicEngine, player: PlayerId, zone: ZoneKind) -> usize {
    engine.objects_in(engine.location(zone, Some(player))).len()
}

pub(super) fn cast(engine: &mut MagicEngine, driver: &mut Driver) {
    let object = object_in(engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object });
    driver.resolve(engine);
}

#[test]
fn a_mill_after_a_draw_takes_the_cards_below_the_drawn_card() {
    let (mut engine, mut driver) = game("Draw a card, then mill two cards.", 1);
    let library = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PLAYER)))
        .to_vec();
    cast(&mut engine, &mut driver);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 1);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Library), library.len() - 3);
    // The spell and the two milled cards.
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), 3);
}

#[test]
fn a_draw_after_a_mill_takes_the_card_below_the_milled_cards() {
    let (mut engine, mut driver) = game("Mill two cards. Draw a card.", 1);
    let library = count(&engine, PLAYER, ZoneKind::Library);
    cast(&mut engine, &mut driver);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 1);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Library), library - 3);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), 3);
}

/// "Its controller" after a destruction is the controller the creature had
/// as it left the battlefield (rule 608.2h).
#[test]
fn its_controller_after_a_destruction_gains_the_life() {
    let (mut engine, mut driver) = game("Destroy target creature. Its controller gains 3 life.", 1);
    put_bears_onto_the_battlefield(&mut engine, OPPONENT);
    let bears = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bears));
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard + 1);
    assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 23);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 20);
}

/// Put the first bears in the opponent's hand onto the battlefield under
/// `controller`'s control.
pub(super) fn put_bears_onto_the_battlefield(engine: &mut MagicEngine, controller: PlayerId) {
    place_bears(engine, controller, false);
}

fn place_bears(engine: &mut MagicEngine, controller: PlayerId, tapped: bool) {
    let bears = object_in(engine, Some(OPPONENT), ZoneKind::Hand, BEARS);
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        engine,
        bears,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: controller,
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
}

/// Mana a spell adds stays in its controller's pool after a later
/// instruction resolves.
#[test]
fn added_mana_stays_in_the_pool_through_a_later_draw() {
    let (mut engine, mut driver) = game("Add {B}{B}{B}. Draw a card.", 1);
    cast(&mut engine, &mut driver);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 1);
    let pool: Vec<_> = engine
        .player(PLAYER)
        .expect("player")
        .mana
        .iter()
        .map(|unit| (unit.kind, unit.amount.get()))
        .collect();
    assert_eq!(pool, [(crate::state::ManaKind::Black, 3)]);
}

/// Whether each token `player` controls on the battlefield is tapped.
fn tokens(engine: &MagicEngine, player: PlayerId) -> Vec<bool> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .filter(|object| engine.controller(**object) == Some(player))
        .filter_map(|object| engine.state.objects().get(*object))
        .filter(|object| object.is_token())
        .map(|object| {
            let ObjectRole::Permanent(permanent) = &object.role else {
                panic!("a battlefield object is a permanent");
            };
            permanent.tapped
        })
        .collect()
}

/// The target player creates the tokens and controls them; they enter
/// tapped. A later draw is the spell controller's.
#[test]
fn a_target_player_creates_tapped_tokens() {
    let (mut engine, mut driver) = game(
        "Target player creates two tapped 2/2 black Zombie creature tokens. Draw a card.",
        1,
    );
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Player(OPPONENT));
    driver.resolve(&mut engine);
    assert_eq!(tokens(&engine, OPPONENT), [true, true]);
    assert!(tokens(&engine, PLAYER).is_empty());
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 1);
}

/// Each player draws, in turn order; each opponent loses life and the
/// controller does not.
#[test]
fn a_player_set_reaches_each_player_it_names() {
    let (mut engine, mut driver) = game("Each player draws a card.", 1);
    let hands = [PLAYER, OPPONENT].map(|player| count(&engine, player, ZoneKind::Hand));
    cast(&mut engine, &mut driver);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hands[0]);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Hand), hands[1] + 1);

    let (mut engine, mut driver) = game("Each opponent loses 2 life.", 1);
    cast(&mut engine, &mut driver);
    assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 18);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 20);
}

/// The cantrip is part of the same spell across the newline (rule
/// 608.2b). Losing its only target stops both instructions.
#[test]
fn a_multiline_cantrip_checks_the_target_before_untapping_and_drawing() {
    for lost in [false, true] {
        let (mut engine, mut driver) = game("Untap target creature.\nDraw a card.", 1);
        place_bears(&mut engine, OPPONENT, true);
        let bears = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
        let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bears));
        if lost {
            move_to_zone(
                &mut engine,
                bears,
                ZoneKind::Graveyard,
                Some(OPPONENT),
                ObjectRole::ZoneCard,
                8,
            );
        }
        super::test_support::assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), usize::from(!lost));
        if !lost {
            let ObjectRole::Permanent(permanent) =
                &engine.state.objects().get(bears).expect("bear").role
            else {
                panic!("target remains a creature");
            };
            assert!(!permanent.tapped);
        }
        super::test_support::assert_recipient_roots(&engine);
    }
}

#[test]
fn player_and_planeswalker_domains_distinguish_a_target_opponent() {
    use super::test_support::assert_recipient_roots;
    for (domain, may_choose_self) in [
        ("player or planeswalker", true),
        ("opponent or planeswalker", false),
        ("opponent", false),
    ] {
        let text = format!("Sequence Probe deals 3 damage to target {domain}.");
        let (mut engine, mut driver) = game(&text, 1);
        put_bears_onto_the_battlefield(&mut engine, OPPONENT);
        let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object },
            text,
        );
        let crate::MagicOutcome::Suspended(decision) = outcome else {
            panic!("target decision: {outcome:?}");
        };
        let legal = &decision.groups[0].legal_targets;
        assert_eq!(legal.contains(&Target::Player(PLAYER)), may_choose_self);
        assert!(legal.contains(&Target::Player(OPPONENT)));
        assert_eq!(legal.len(), 1 + usize::from(may_choose_self));
        let choice = decision.choose_single(Target::Player(OPPONENT)).unwrap();
        driver.commit(&mut engine, PLAYER, choice);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 17);
        assert_eq!(engine.player(PLAYER).unwrap().life.get(), 20);
        assert_recipient_roots(&engine);
    }
}

/// One instruction applies to its whole player set (rule 608.2h). A later
/// draw belongs only to the controller and happens once.
#[test]
fn a_single_batch_reaches_all_and_only_the_named_players() {
    use super::test_support::assert_recipient_roots;
    for (who, life) in [("each opponent", 20), ("each player", 18)] {
        let (mut engine, mut driver) = game(&format!("Sequence Probe deals 2 damage to {who}."), 1);
        cast(&mut engine, &mut driver);
        assert_eq!(engine.player(PLAYER).unwrap().life.get(), life);
        assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 18);
        assert_recipient_roots(&engine);
    }

    let (mut engine, mut driver) = game("Each opponent gets a poison counter.\nDraw a card.", 1);
    let before = count(&engine, PLAYER, ZoneKind::Hand);
    cast(&mut engine, &mut driver);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), before);
    assert_eq!(
        engine.player(OPPONENT).unwrap().counters[&super::POISON_COUNTER].get(),
        1
    );
    assert!(
        !engine
            .player(PLAYER)
            .unwrap()
            .counters
            .contains_key(&super::POISON_COUNTER)
    );
    assert_recipient_roots(&engine);
}

/// Rules 502.3 and 608.2c. The initial tap can be redundant. The next
/// untap is still skipped, and the following one is not.
#[test]
fn a_frozen_target_skips_exactly_one_untap_step() {
    use super::test_support::assert_recipient_roots;
    for initially_tapped in [false, true] {
        let (mut engine, mut driver) = game(
            "Tap target creature. It doesn't untap during its controller's next untap step.",
            2,
        );
        place_bears(&mut engine, OPPONENT, initially_tapped);
        let bears = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
        let tapped = |engine: &MagicEngine| {
            let ObjectRole::Permanent(state) = &engine.state.objects().get(bears).unwrap().role
            else {
                panic!("creature");
            };
            state.tapped
        };
        let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bears));
        driver.resolve(&mut engine);
        assert!(tapped(&engine));
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.finish_turn(&mut engine);
        assert_eq!(engine.active_player(), Some(OPPONENT));
        assert!(tapped(&engine));
        assert_recipient_roots(&engine);
        driver.finish_turn(&mut engine);
        driver.finish_turn(&mut engine);
        assert_eq!(engine.active_player(), Some(OPPONENT));
        assert!(!tapped(&engine));
        assert_recipient_roots(&engine);
    }
}

#[test]
fn energy_is_added_to_the_spell_controllers_counters() {
    use super::test_support::assert_recipient_roots;
    let (mut engine, mut driver) = game(
        "You draw two cards, lose 2 life, and get {E}{E} (two energy counters).",
        2,
    );
    let before = count(&engine, PLAYER, ZoneKind::Hand);
    cast(&mut engine, &mut driver);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), before + 1);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 18);
    let energy = super::counter_kind::ENERGY_COUNTER;
    assert_eq!(
        engine.active_game().players[&PLAYER].counters[&energy].get(),
        2
    );
    assert!(
        !engine.active_game().players[&OPPONENT]
            .counters
            .contains_key(&energy)
    );
    assert_recipient_roots(&engine);
}

#[test]
fn counted_token_batches_use_the_controllers_creatures_before_creation() {
    use super::test_support::assert_recipient_roots;
    for controlled in [0, 2] {
        let (mut engine, mut driver) = game(
            "Create a tapped 1/1 white Soldier creature token for each creature you control.",
            4,
        );
        for _ in 0..controlled {
            put_bears_onto_the_battlefield(&mut engine, PLAYER);
        }
        put_bears_onto_the_battlefield(&mut engine, OPPONENT);
        cast(&mut engine, &mut driver);
        assert_eq!(tokens(&engine, PLAYER), vec![true; controlled]);
        assert!(tokens(&engine, OPPONENT).is_empty());
        assert_recipient_roots(&engine);
    }
}

#[test]
fn exiled_target_power_and_controller_refer_to_the_same_permanent() {
    let (mut engine, mut driver) = game(
        "Exile target creature. Its controller gains life equal to its power.",
        1,
    );
    put_bears_onto_the_battlefield(&mut engine, PLAYER);
    let bears = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bears));
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 22);
    assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 20);
    super::test_support::assert_recipient_roots(&engine);
}

#[test]
fn announced_x_supplies_every_instruction_once_even_at_zero() {
    use super::test_support::{FOREST, assert_recipient_roots, node_fixture_pack, play_land};
    use crate::MagicOutcome;
    let source = serde_json::json!({
        "oracle_id": SPELL, "name": "Sequence Probe", "layout": "normal",
        "mana_cost": "{X}", "type_line": "Sorcery",
        "oracle_text": "You gain X life and draw X cards.", "keywords": [],
    });
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = node_fixture_pack(&format!("{source}\n{forest}"));
    for x in [0_i64, 1] {
        let mut engine = engine_with_cardpack_and_opening(
            MatchId([73; 16]),
            pack.clone(),
            &[SPELL, SPELL, FOREST, SPELL],
            &[FOREST; 4],
            3,
        );
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        play_land(&mut engine, &mut driver, PLAYER, FOREST);
        let activation = engine.available_mana_abilities(PLAYER)[0];
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateManaAbility { activation },
        );
        let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        let MagicOutcome::SuspendedVariables(variables) = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object },
            String::new(),
        ) else {
            panic!("expected the X announcement");
        };
        assert_eq!(variables.variables.len(), 1);
        driver.checkpoint(&engine);
        driver.commit(&mut engine, PLAYER, variables.choose_x(x.into()).unwrap());
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PLAYER).unwrap().life.get(), 20 + x);
        assert_eq!(
            count(&engine, PLAYER, ZoneKind::Hand),
            1 + usize::try_from(x).unwrap()
        );
        assert_recipient_roots(&engine);
    }
}

#[test]
fn destroying_a_target_keeps_its_mana_value_for_the_next_instruction() {
    let (mut engine, mut driver) = game(
        "Destroy target creature. Its controller gains life equal to its mana value.",
        1,
    );
    put_bears_onto_the_battlefield(&mut engine, PLAYER);
    let bears = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bears));
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard + 1);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 22);
    assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 20);
    super::test_support::assert_recipient_roots(&engine);
}

#[test]
fn sacrifice_lets_the_affected_player_choose_among_their_creatures() {
    use super::test_support::assert_recipient_roots;
    for (text, targeted) in [
        ("Target player sacrifices a creature of their choice.", true),
        (
            "Each opponent sacrifices a creature of their choice.",
            false,
        ),
    ] {
        let (mut engine, mut driver) = game(text, 4);
        put_bears_onto_the_battlefield(&mut engine, PLAYER);
        put_bears_onto_the_battlefield(&mut engine, OPPONENT);
        put_bears_onto_the_battlefield(&mut engine, OPPONENT);
        let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        if targeted {
            driver.cast_target(&mut engine, PLAYER, spell, Target::Player(OPPONENT));
        } else {
            driver.commit(
                &mut engine,
                PLAYER,
                MagicCommand::CastSpell { object: spell },
            );
        }
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        let choice = engine
            .pending_object_group_decision()
            .unwrap_or_else(|| panic!("{text}: expected sacrifice, got {outcome:?}"));
        assert_eq!((choice.player, choice.authority), (OPPONENT, OPPONENT));
        assert_eq!(
            choice.kind,
            crate::ObjectGroupChoiceKind::SacrificePermanents
        );
        assert_eq!((choice.minimum, choice.maximum), (1, 1));
        assert_eq!(choice.candidates.len(), 2);
        assert!(
            choice
                .candidates
                .iter()
                .all(|candidate| engine.controller(*candidate) == Some(OPPONENT))
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(
            &mut engine,
            OPPONENT,
            choice.choose(vec![choice.candidates[1]]).unwrap(),
        );
        assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), 1);
        let remaining = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        assert!(remaining.contains(&choice.candidates[0]));
        assert!(!remaining.contains(&choice.candidates[1]));
        assert_eq!(remaining.len(), 2);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn extra_turns_are_granted_to_the_announced_player() {
    use super::test_support::assert_recipient_roots;
    for (text, count) in [
        ("Target player takes an extra turn after this one.", 1),
        ("Target player takes two extra turns after this one.", 2),
    ] {
        let (mut engine, mut driver) = game(text, 1);
        let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        driver.cast_target(&mut engine, PLAYER, spell, Target::Player(OPPONENT));
        driver.resolve(&mut engine);
        assert_eq!(engine.active_flow().turn.upcoming_turns_len(), count);
        assert!(
            engine
                .active_flow()
                .turn
                .upcoming_turns_iter()
                .all(|grant| grant.player == OPPONENT)
        );
        assert_recipient_roots(&engine);
        driver.finish_turn(&mut engine);
        assert_eq!(engine.active_player(), Some(OPPONENT));
        assert_eq!(engine.active_flow().turn.upcoming_turns_len(), count - 1);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn detain_lasts_until_the_next_turn_of_the_spells_controller() {
    use super::{detain::is_detained, test_support::assert_recipient_roots};
    let (mut engine, mut driver) = game(
        "Detain target creature an opponent controls.\nDraw a card.",
        2,
    );
    put_bears_onto_the_battlefield(&mut engine, OPPONENT);
    let bears = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
    let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, PLAYER, spell, Target::Object(bears));
    driver.resolve(&mut engine);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 2);
    assert!(is_detained(&engine, bears));
    assert_recipient_roots(&engine);
    driver.finish_turn(&mut engine);
    assert!(is_detained(&engine, bears));
    assert_recipient_roots(&engine);
    driver.finish_turn(&mut engine);
    assert!(!is_detained(&engine, bears));
    assert_recipient_roots(&engine);
}

#[test]
fn detain_applies_to_exactly_the_selected_group() {
    use super::{detain::is_detained, test_support::assert_recipient_roots};
    for size in 0..=2 {
        let (mut engine, mut driver) = game(
            "Detain up to two target creatures your opponents control.",
            2,
        );
        for _ in 0..2 {
            put_bears_onto_the_battlefield(&mut engine, OPPONENT);
        }
        let bears = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .to_vec();
        assert_eq!(bears.len(), 2);
        let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object },
            String::new(),
        );
        let crate::MagicOutcome::Suspended(decision) = outcome else {
            panic!("{outcome:?}")
        };
        let command = MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups: vec![crate::TargetSelection {
                group_id: decision.groups[0].id,
                targets: bears[..size].iter().copied().map(Target::Object).collect(),
                divisions: Vec::new(),
            }],
        };
        driver.commit(&mut engine, PLAYER, command);
        driver.resolve(&mut engine);
        for (index, bear) in bears.iter().enumerate() {
            assert_eq!(is_detained(&engine, *bear), index < size);
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn group_mill_moves_only_the_top_cards_of_each_affected_library() {
    use super::test_support::assert_recipient_roots;
    for (text, own) in [
        ("Each player mills two cards.", 2),
        ("Each opponent mills two cards.", 0),
    ] {
        let (mut engine, mut driver) = game(text, 2);
        let libraries = [PLAYER, OPPONENT].map(|player| {
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(player)))
                .to_vec()
        });
        cast(&mut engine, &mut driver);
        for (user, library, milled) in [(PLAYER, &libraries[0], own), (OPPONENT, &libraries[1], 2)]
        {
            let remaining = engine.objects_in(engine.location(ZoneKind::Library, Some(user)));
            assert_eq!(remaining, &library[..library.len() - milled]);
            let spell = usize::from(user == PLAYER);
            assert_eq!(count(&engine, user, ZoneKind::Graveyard), milled + spell);
        }
        assert_recipient_roots(&engine);
    }
}

#[test]
fn damage_to_a_target_and_the_controller_precedes_the_draw() {
    use super::test_support::assert_recipient_roots;
    use crate::state::MagicEventKind;
    for (target, life) in [(PLAYER, [15, 20]), (OPPONENT, [17, 18])] {
        let (mut engine, mut driver) = game(
            "Sequence Probe deals 2 damage to any target and 3 damage to you.\nDraw a card.",
            1,
        );
        let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        driver.cast_target(&mut engine, PLAYER, object, Target::Player(target));
        driver.resolve(&mut engine);
        let batches = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter(|event| matches!(&event.kind, MagicEventKind::DamageDealt(_)))
            .count();
        assert_eq!(batches, 1);
        assert_eq!(
            [PLAYER, OPPONENT].map(|p| engine.player(p).unwrap().life.get()),
            life
        );
        assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 1);
        assert_recipient_roots(&engine);
    }
}
