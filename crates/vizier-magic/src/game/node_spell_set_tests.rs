//! A node-lowered effect on a set of permanents acts on every member that
//! satisfies the set's filter, in one simultaneous batch.

use super::node_spell_sequence_tests::{
    OPPONENT, PLAYER, SPELL, cast, count, game, put_bears_onto_the_battlefield,
};
use crate::MagicEngine;
use crate::state::ZoneKind;
use vizier_core::{ObjectId, PlayerId};

/// A game whose battlefield holds two of the opponent's bears and one bears
/// the player controls. The opponent owns all three.
fn board(text: &str) -> (MagicEngine, super::test_support::Driver) {
    let (mut engine, driver) = game(text, 3);
    for controller in [OPPONENT, OPPONENT, PLAYER] {
        put_bears_onto_the_battlefield(&mut engine, controller);
    }
    assert_eq!(battlefield(&engine).len(), 3);
    (engine, driver)
}

fn battlefield(engine: &MagicEngine) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec()
}

fn controlled_by(engine: &MagicEngine, player: PlayerId) -> Vec<ObjectId> {
    battlefield(engine)
        .into_iter()
        .filter(|object| engine.controller(*object) == Some(player))
        .collect()
}

/// "Creatures you don't control" reads each creature's controller, not
/// its owner: the opponent's bears that the player controls survive.
#[test]
fn a_board_wipe_destroys_only_the_creatures_its_controller_does_not_control() {
    let (mut engine, mut driver) = board("Destroy all creatures you don't control.");
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    cast(&mut engine, &mut driver);
    assert_eq!(battlefield(&engine), controlled_by(&engine, PLAYER));
    assert_eq!(battlefield(&engine).len(), 1);
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard + 2);
}

/// Each creature returns to its owner's hand (rule 400.3), including the
/// one another player controls.
#[test]
fn a_mass_bounce_returns_each_creature_to_its_owners_hand() {
    let (mut engine, mut driver) = board("Return all creatures to their owners' hands.");
    let hands = [OPPONENT, PLAYER].map(|player| count(&engine, player, ZoneKind::Hand));
    cast(&mut engine, &mut driver);
    assert!(battlefield(&engine).is_empty());
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Hand), hands[0] + 3);
    // The player's hand loses only the cast spell.
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), hands[1] - 1);
}

#[test]
fn a_mass_exile_exiles_every_creature() {
    let (mut engine, mut driver) = board("Exile all creatures.");
    cast(&mut engine, &mut driver);
    assert!(battlefield(&engine).is_empty());
    let exile = engine.objects_in(engine.location(ZoneKind::Exile, None));
    assert_eq!(exile.len(), 3);
}

/// Two damage to each 2/2 is lethal to all three; state-based actions put
/// them into their owner's graveyard together.
#[test]
fn damage_to_each_creature_is_dealt_to_every_creature() {
    let (mut engine, mut driver) = board("Sequence Probe deals 2 damage to each creature.");
    let graveyard = count(&engine, OPPONENT, ZoneKind::Graveyard);
    cast(&mut engine, &mut driver);
    assert!(battlefield(&engine).is_empty());
    assert_eq!(count(&engine, OPPONENT, ZoneKind::Graveyard), graveyard + 3);
}

/// Only the creature the spell's controller controls gets the counter.
#[test]
fn a_counter_on_each_creature_you_control_skips_the_others() {
    let (mut engine, mut driver) = board("Put a +1/+1 counter on each creature you control.");
    cast(&mut engine, &mut driver);
    let counters = |object| {
        engine
            .state
            .objects()
            .get(object)
            .expect("object")
            .counters
            .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
            .map_or(0, |amount| amount.get())
    };
    let [mine] = controlled_by(&engine, PLAYER)[..] else {
        panic!("one creature the player controls");
    };
    assert_eq!(counters(mine), 1);
    let theirs = controlled_by(&engine, OPPONENT);
    assert_eq!(theirs.len(), 2);
    assert!(theirs.into_iter().all(|object| counters(object) == 0));
}

/// A count reads the selection when the instruction is performed: the
/// player controls one creature, the opponent two.
#[test]
fn a_count_of_creatures_reads_each_players_permanents() {
    let (mut engine, mut driver) = board("You gain 1 life for each creature you control.");
    cast(&mut engine, &mut driver);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 21);

    let (mut engine, mut driver) =
        board("Target player loses 1 life for each creature they control.");
    let spell = super::test_support::object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, PLAYER, spell, crate::Target::Player(OPPONENT));
    driver.resolve(&mut engine);
    assert_eq!(engine.player(OPPONENT).unwrap().life.get(), 18);
}

/// Damage equal to a count: the opponents control two creatures, which is
/// lethal to the player's 2/2.
#[test]
fn damage_equal_to_a_count_is_dealt_as_one_amount() {
    let (mut engine, mut driver) = board(
        "Sequence Probe deals damage to target creature equal to the number of creatures your opponents control.",
    );
    let mine = controlled_by(&engine, PLAYER)[0];
    let spell = super::test_support::object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, PLAYER, spell, crate::Target::Object(mine));
    driver.resolve(&mut engine);
    assert!(!battlefield(&engine).contains(&mine));
    assert_eq!(battlefield(&engine).len(), 2);
}

#[test]
fn damage_to_creatures_and_players_is_one_event() {
    use super::test_support::assert_recipient_roots;
    use crate::state::MagicEventKind;
    let (mut engine, mut driver) =
        board("Sequence Probe deals 2 damage to each creature and each player.");
    cast(&mut engine, &mut driver);
    let batches: Vec<_> = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            if let MagicEventKind::DamageDealt(damage) = &event.kind {
                assert_eq!(damage.assignments.len(), 1);
                Some(damage.assignments[0].recipients.len())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(batches, [5]);
    assert!(battlefield(&engine).is_empty());
    for player in [PLAYER, OPPONENT] {
        assert_eq!(engine.player(player).unwrap().life.get(), 18);
    }
    assert_recipient_roots(&engine);
}

#[test]
fn a_targeted_creature_deals_its_own_current_power_in_damage() {
    use super::test_support::{assert_recipient_roots, object_in};
    use crate::state::{DamageRecipient, MagicEventKind, ObjectReference};
    use crate::{MagicCommand, MagicOutcome, Target, TargetSelection};

    for (text, expected) in [
        (
            "Target creature you control deals damage equal to its power to target creature an opponent controls.",
            2,
        ),
        (
            "Target creature you control gets +1/+1 until end of turn. It deals damage equal to its power to target creature you don't control.",
            3,
        ),
    ] {
        let (mut engine, mut driver) = board(text);
        let source = controlled_by(&engine, PLAYER)[0];
        let recipient = controlled_by(&engine, OPPONENT)[0];
        let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        let result = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object },
            String::new(),
        );
        let MagicOutcome::Suspended(decision) = result else {
            panic!("two announced targets: {result:?}");
        };
        assert_eq!(decision.groups.len(), 2);
        let groups = decision
            .groups
            .iter()
            .zip([source, recipient])
            .map(|(group, target)| {
                assert!(group.legal_targets.contains(&Target::Object(target)));
                TargetSelection {
                    group_id: group.id,
                    targets: vec![Target::Object(target)],
                    divisions: Vec::new(),
                }
            })
            .collect();
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseTargets {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                groups,
            },
        );
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        let mut dealt = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter_map(|event| {
                if let MagicEventKind::DamageDealt(damage) = &event.kind {
                    Some(&damage.assignments)
                } else {
                    None
                }
            });
        let [assignment] = dealt.next().expect("power damage").as_slice() else {
            panic!("one source")
        };
        assert!(dealt.next().is_none());
        assert_eq!(assignment.source, ObjectReference::Live(source));
        assert!(!assignment.combat);
        assert!(matches!(assignment.recipients.as_slice(),
            [DamageRecipient::Object {object, amount}] if *object == recipient && amount.get() == expected));
        assert!(battlefield(&engine).contains(&source));
        assert!(!battlefield(&engine).contains(&recipient));
        assert_recipient_roots(&engine);
    }
}
