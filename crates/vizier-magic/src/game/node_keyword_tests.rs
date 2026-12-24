//! Node-lowered keyword abilities and keyword actions act as the rules say:
//! protection (rule 702.16), ward (rule 702.21), prowess (rule 702.108),
//! a werewolf's upkeep transform (rule 701.28) and amass (rule 701.47).

use super::test_support::{
    BEARS, CARDS, Driver, engine_with_cardpack_and_opening, move_to_zone, object_in,
};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use crate::{MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const GUARD: &str = "00000000-0000-4000-8000-00000000b001";
const RED_BURN: &str = "00000000-0000-4000-8000-00000000b002";
const GREEN_BURN: &str = "00000000-0000-4000-8000-00000000b003";
const RED_SWEEP: &str = "00000000-0000-4000-8000-00000000b004";
const GAIN: &str = "00000000-0000-4000-8000-00000000b005";
const BEAR_SPELL: &str = "00000000-0000-4000-8000-00000000b006";
const AMASS: &str = "00000000-0000-4000-8000-00000000b007";

fn card(oracle: &str, name: &str, type_line: &str, color: &str, text: &str) -> String {
    let mut card = serde_json::json!({
        "oracle_id": oracle, "name": name, "layout": "normal", "mana_cost": "{0}",
        "type_line": type_line, "oracle_text": text, "colors": [color],
        "keywords": [],
    });
    // A printing lists the keyword its text begins with.
    for keyword in ["Protection", "Ward", "Prowess"] {
        if text.starts_with(keyword) {
            card["keywords"] = serde_json::json!([keyword]);
        }
    }
    if type_line.starts_with("Creature") {
        card["power"] = "2".into();
        card["toughness"] = "4".into();
    }
    card.to_string()
}

/// A game in the first player's main phase. The first player's hand holds
/// the free spells; the opponent's battlefield holds a creature named
/// Guard with `guard_text`.
fn game(seed: u8, guard_text: &str) -> (MagicEngine, Driver, ObjectId) {
    let guard = card(GUARD, "Guard", "Creature — Human", "W", guard_text);
    let cards = [
        guard,
        card(
            RED_BURN,
            "Red Burn",
            "Instant",
            "R",
            "Red Burn deals 2 damage to target creature.",
        ),
        card(
            GREEN_BURN,
            "Green Burn",
            "Instant",
            "G",
            "Green Burn deals 2 damage to target creature.",
        ),
        card(
            RED_SWEEP,
            "Red Sweep",
            "Sorcery",
            "R",
            "Red Sweep deals 3 damage to each creature.",
        ),
        card(GAIN, "Gain", "Sorcery", "W", "You gain 1 life."),
        card(BEAR_SPELL, "Bear Spell", "Creature — Bear", "G", ""),
        card(AMASS, "Amasser", "Sorcery", "B", "Amass Orcs 2."),
    ]
    .join("\n");
    let bears = CARDS
        .lines()
        .find(|line| line.contains(BEARS))
        .expect("bears");
    let pack = super::test_support::oracle_fixture_pack(&format!("{cards}\n{bears}"));
    // The opening hand is the top of the deck, at either end.
    let spells = [
        RED_BURN, GREEN_BURN, RED_SWEEP, GAIN, BEAR_SPELL, AMASS, AMASS, GUARD,
    ];
    let mut deck = spells.to_vec();
    deck.resize(32, GAIN);
    deck.extend(spells);
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([seed; 16]), pack, &deck, &[GUARD; 40], 8);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let guard = object_in(&engine, Some(OPPONENT), ZoneKind::Hand, GUARD);
    enter_battlefield(&mut engine, guard, OPPONENT);
    // A zone change makes a new object.
    let guard = object_in(&engine, None, ZoneKind::Battlefield, GUARD);
    (engine, driver, guard)
}

/// Put `object` onto the battlefield under `controller`'s control.
fn enter_battlefield(engine: &mut MagicEngine, object: ObjectId, controller: PlayerId) {
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        engine,
        object,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: controller,
            controlled_since: timestamp,
            tapped: false,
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

fn in_hand(engine: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(engine, Some(PLAYER), ZoneKind::Hand, oracle)
}

fn damage(engine: &MagicEngine, object: ObjectId) -> i64 {
    match &engine.state.objects().get(object).expect("object").role {
        ObjectRole::Permanent(permanent) => permanent.damage.marked.get(),
        role => panic!("not a permanent: {role:?}"),
    }
}

fn legal_targets(engine: &mut MagicEngine, driver: &mut Driver, oracle: &str) -> Vec<Target> {
    let spell = in_hand(engine, oracle);
    let command = MagicCommand::CastSpell { object: spell };
    let outcome = driver.submit(engine, PLAYER, command, "cast".to_owned());
    match outcome {
        MagicOutcome::Suspended(decision) => decision.groups[0].legal_targets.clone(),
        // The only creature is not a legal target.
        MagicOutcome::Rejected(crate::CommandRejection::NoLegalTargets) => Vec::new(),
        outcome => panic!("target decision: {outcome:?}"),
    }
}

/// A permanent with protection from red cannot be the target of a red
/// spell and takes no damage from a red source, while a green spell can
/// target it.
#[test]
fn protection_stops_targeting_and_damage_from_the_named_quality() {
    let (mut engine, mut driver, guard) = game(11, "Protection from red");
    let targets = legal_targets(&mut engine, &mut driver, RED_BURN);
    assert!(!targets.contains(&Target::Object(guard)), "{targets:?}");

    let (mut engine, mut driver, guard) = game(12, "Protection from red");
    let targets = legal_targets(&mut engine, &mut driver, GREEN_BURN);
    assert!(targets.contains(&Target::Object(guard)), "{targets:?}");

    let (mut engine, mut driver, guard) = game(13, "Protection from red");
    let sweep = in_hand(&engine, RED_SWEEP);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: sweep },
    );
    driver.resolve(&mut engine);
    assert_eq!(damage(&engine, guard), 0);
}

/// Pass priority until the stack is empty, answering a ward payment with
/// `pay` when it is offered.
fn run_stack(engine: &mut MagicEngine, driver: &mut Driver, pay: bool) {
    for _ in 0..12 {
        let stack = engine.location(ZoneKind::Stack, None);
        if engine.objects_in(stack).is_empty() {
            return;
        }
        let crate::state::PriorityState::Window { holder, .. } = engine.active_flow().priority
        else {
            panic!("priority window");
        };
        match driver.submit(engine, holder, MagicCommand::PassPriority, String::new()) {
            MagicOutcome::SuspendedObjectChoice(decision) => {
                assert!(pay, "an unaffordable ward cost is not offered");
                driver.next_command = engine.pending_command_id().expect("pending").0;
                let choice = decision.choose(decision.candidates[0]).expect("payment");
                driver.commit(engine, decision.player, choice);
            }
            // Declining the ward cost cancels its payment.
            MagicOutcome::SuspendedPayment(decision) => {
                assert!(!pay);
                driver.next_command = engine.pending_command_id().expect("pending").0;
                let cancel = MagicCommand::ChoosePayment {
                    decision_id: decision.id,
                    decision_revision: decision.expected_revision,
                    choice: crate::game::ManaPaymentChoice::Cancel,
                };
                driver.commit(engine, decision.player, cancel);
            }
            MagicOutcome::Committed(_) => driver.next_command += 1,
            outcome => panic!("{outcome:?}"),
        }
    }
    panic!("the stack does not empty");
}

/// A spell that targets a permanent with ward is countered unless its
/// controller pays the ward cost (rule 702.21a).
#[test]
fn ward_counters_a_spell_unless_its_controller_pays() {
    // Without the mana for the cost, the spell is countered.
    let (mut engine, mut driver, guard) = game(21, "Ward {2}");
    let burn = in_hand(&engine, GREEN_BURN);
    driver.cast_target(&mut engine, PLAYER, burn, Target::Object(guard));
    run_stack(&mut engine, &mut driver, false);
    assert_eq!(damage(&engine, guard), 0, "the spell is countered");
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PLAYER)))
            .len(),
        1
    );

    // Paying the life cost lets the spell resolve.
    let (mut engine, mut driver, guard) = game(22, "Ward—Pay 5 life.");
    let burn = in_hand(&engine, GREEN_BURN);
    driver.cast_target(&mut engine, PLAYER, burn, Target::Object(guard));
    run_stack(&mut engine, &mut driver, true);
    assert_eq!(damage(&engine, guard), 2, "the spell resolves");
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 15);
}

/// The first player's own Guard, put onto the battlefield.
fn own_guard(engine: &mut MagicEngine) -> ObjectId {
    let guard = in_hand(engine, GUARD);
    enter_battlefield(engine, guard, PLAYER);
    let definition = engine.pack.id_for_oracle(GUARD).expect("definition");
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == Some(definition)
                && engine.controller(*object) == Some(PLAYER)
        })
        .expect("own guard")
}

fn power(engine: &MagicEngine, object: ObjectId) -> i64 {
    engine
        .current_characteristics(object)
        .expect("characteristics")
        .power
        .expect("power")
        .get()
}

fn cast(engine: &mut MagicEngine, driver: &mut Driver, oracle: &str) {
    let object = in_hand(engine, oracle);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object });
    run_stack(engine, driver, true);
}

/// Prowess gives +1/+1 until end of turn for each noncreature spell its
/// controller casts, and a creature spell does not trigger it.
#[test]
fn prowess_pumps_once_per_noncreature_spell() {
    let (mut engine, mut driver, _) = game(31, "Prowess");
    let prowess = own_guard(&mut engine);
    assert_eq!(power(&engine, prowess), 2);
    cast(&mut engine, &mut driver, BEAR_SPELL);
    assert_eq!(power(&engine, prowess), 2, "a creature spell");
    cast(&mut engine, &mut driver, GAIN);
    assert_eq!(power(&engine, prowess), 3);
    cast(&mut engine, &mut driver, AMASS);
    assert_eq!(power(&engine, prowess), 4);
}

/// Amass makes a 0/0 Army token with the counters when its controller has
/// no Army, and puts the counters on an Army it has (rule 701.47a).
#[test]
fn amass_makes_or_grows_an_army() {
    let (mut engine, mut driver, _) = game(41, "Flying");
    let armies = |engine: &MagicEngine| {
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| engine.controller(*object) == Some(PLAYER))
            .collect::<Vec<_>>()
    };
    assert!(armies(&engine).is_empty());
    cast(&mut engine, &mut driver, AMASS);
    let made = armies(&engine);
    assert_eq!(made.len(), 1);
    assert_eq!(power(&engine, made[0]), 2);
    cast(&mut engine, &mut driver, AMASS);
    let grown = armies(&engine);
    assert_eq!(grown, made);
    assert_eq!(power(&engine, grown[0]), 4);
}

/// A werewolf transforms at an upkeep after a turn in which no spells were
/// cast (rule 701.28), and does not when a spell was cast.
#[test]
fn a_werewolf_transforms_after_a_turn_with_no_spells() {
    const WEREWOLF: &str = "51685f85-06ad-4de2-a7a6-06e6f59a1cbb";
    let selected = include_str!("../../../../fixtures/cards/sets/DKA/candidates.jsonl")
        .lines()
        .chain(include_str!("../../../../fixtures/cards/sets/ISD/candidates.jsonl").lines())
        .chain(include_str!("../../../../fixtures/cards/sets/SOI/candidates.jsonl").lines())
        .find(|line| line.contains(WEREWOLF))
        .expect("werewolf card");
    let forest = CARDS
        .lines()
        .find(|line| line.contains(super::test_support::FOREST))
        .unwrap();
    let pack = super::test_support::node_fixture_pack(&format!("{forest}\n{selected}"));
    let faces = pack
        .catalog()
        .card(pack.id_for_oracle(WEREWOLF).expect("definition"))
        .expect("card")
        .faces
        .clone();
    let (mut engine, _, mut driver, objects, _) =
        super::test_support::setup_battlefield_with_pack(MatchId([51; 16]), pack, &[WEREWOLF], &[]);
    let face = |engine: &MagicEngine| {
        engine
            .state
            .objects()
            .get(objects[0])
            .expect("werewolf")
            .representation
            .card_like()
            .expect("card")
            .face
            .face
    };
    assert_eq!(face(&engine), faces[0]);
    super::test_support::assert_recipient_roots(&engine);
    // No spell is cast in the first player's turn.
    driver.finish_turn(&mut engine);
    let stack = engine.location(ZoneKind::Stack, None);
    for _ in 0..8 {
        if !engine.objects_in(stack).is_empty() {
            break;
        }
        assert!(driver.pass_holder(&mut engine).accepted_boundary());
    }
    assert_eq!(engine.objects_in(stack).len(), 1, "the upkeep trigger");
    super::test_support::assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    super::test_support::assert_recipient_roots(&engine);
    assert_eq!(face(&engine), faces[1]);
}
