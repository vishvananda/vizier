//! Printed commander ninjutsu through the ordinary combat/payment path.
use super::test_support::{BOLT, CARDS, Driver, move_to_zone, object_in};
use crate::state::{
    AttackOrigin, DamageState, ObjectRole, PermanentState, TopologyDescriptor, ZoneKind,
};
use crate::{
    AbilityActivation, BlockAssignment, CardPack, HandSizeSetup, MagicCommand, MagicEngine,
    MagicOutcome, ManaAbilityActivation, ManaPaymentChoice,
};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const YURIKO: &str = "a7043fbd-1dfd-42cf-be4b-cc343d0949e5";
const ATTACKER: &str = "00000000-0000-4000-8000-00000000a049";
const ISLAND: &str = "00000000-0000-4000-8000-00000000a111";
const SWAMP: &str = "00000000-0000-4000-8000-00000000a112";

fn put_fixture_permanent(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    oracle: &str,
) -> ObjectId {
    let card = object_in(engine, Some(player), ZoneKind::Hand, oracle);
    let time = engine.state.next_timestamp;
    move_to_zone(
        engine,
        card,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: time,
            tapped: false,
            tap_state_epoch: time,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: time,
            last_declared_attacker_turn: None,
        }),
        driver.next_command,
    );
    driver.next_command += 1;
    object_in(engine, None, ZoneKind::Battlefield, oracle)
}

fn board(command_zone: bool, blocked: bool) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let yuriko = r#"{"oracle_id":"a7043fbd-1dfd-42cf-be4b-cc343d0949e5","name":"Yuriko, the Tiger's Shadow","layout":"normal","mana_cost":"{1}{U}{B}","type_line":"Legendary Creature — Human Ninja","oracle_text":"Commander ninjutsu {U}{B} ({U}{B}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand or the command zone tapped and attacking.)\nWhenever a Ninja you control deals combat damage to a player, reveal the top card of your library and put that card into your hand. Each opponent loses life equal to that card's mana value.","power":"1","toughness":"3","keywords":["Commander ninjutsu"]}"#;
    let attacker = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a049","name":"Generic Hasty Attacker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Ninja","oracle_text":"Haste","power":"1","toughness":"3","keywords":["Haste"]}"#;
    let island = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a111","name":"Island","layout":"normal","type_line":"Basic Land — Island","mana_cost":"","oracle_text":"({T}: Add {U}.)","produced_mana":["U"]}"#;
    let swamp = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a112","name":"Swamp","layout":"normal","type_line":"Basic Land — Swamp","mana_cost":"","oracle_text":"({T}: Add {B}.)","produced_mana":["B"]}"#;
    let pack =
        CardPack::from_json_lines(&format!("{CARDS}\n{yuriko}\n{attacker}\n{island}\n{swamp}"))
            .expect("printed Yuriko and test sources");
    let id = |oracle| pack.id_for_oracle(oracle).expect("definition");
    let y = id(YURIKO);
    let mut first = vec![id(BOLT); 12];
    first.extend([id(ATTACKER), id(ISLAND), id(SWAMP)]);
    if !command_zone {
        first.push(y);
    }
    let second = vec![id(ATTACKER); 12];
    let topology = TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20.into());
    let hands = [PlayerId(1), PlayerId(2)].map(|player| HandSizeSetup {
        player,
        starting: Some(7),
        maximum: Some(7),
    });
    let commanders = if command_zone {
        vec![(PlayerId(1), y)]
    } else {
        vec![]
    };
    let mut engine = MagicEngine::new_with_fixture_commanders(
        MatchId(*b"yuriko-proof-001"),
        [19; 32],
        pack,
        &topology,
        vec![(PlayerId(1), first), (PlayerId(2), second)],
        &hands,
        &commanders,
    )
    .expect("commander fixture");
    let mut driver = Driver::new();
    for player in [PlayerId(1), PlayerId(2)] {
        driver.commit(&mut engine, player, MagicCommand::KeepOpeningHand);
    }
    driver.enter_main(&mut engine);
    let island = put_fixture_permanent(&mut engine, &mut driver, PlayerId(1), ISLAND);
    let swamp = put_fixture_permanent(&mut engine, &mut driver, PlayerId(1), SWAMP);
    let defender = if blocked {
        Some(put_fixture_permanent(
            &mut engine,
            &mut driver,
            PlayerId(2),
            ATTACKER,
        ))
    } else {
        None
    };
    let attacker = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ATTACKER);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: attacker },
    );
    driver.resolve(&mut engine);
    let attacker = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == engine.card_pack().id_for_oracle(ATTACKER)
                && engine.owner(*object) == Some(PlayerId(1))
        })
        .expect("attacker");
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    let blocks = defender.map_or_else(Vec::new, |blocker| {
        vec![BlockAssignment { blocker, attacker }]
    });
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks },
    );
    for land in [island, swamp] {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: land,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
    let source = object_in(
        &engine,
        if command_zone {
            None
        } else {
            Some(PlayerId(1))
        },
        if command_zone {
            ZoneKind::Command
        } else {
            ZoneKind::Hand
        },
        YURIKO,
    );
    (engine, driver, attacker, source)
}

fn activation(source: ObjectId) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    }
}

fn activate_and_check(command_zone: bool) {
    let (mut engine, mut driver, attacker, source) = board(command_zone, false);
    let before = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
        .last()
        .and_then(|id| engine.card_definition(*id))
        .expect("top card");
    let outcome = driver.submit(&mut engine, PlayerId(1), activation(source), String::new());
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("ninjutsu payment: {outcome:?}")
    };
    assert!(payment.sacrifices.contains(&attacker));
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![attacker],
            },
        },
    );
    assert!(
        engine.player(PlayerId(1)).unwrap().mana.is_empty(),
        "exactly U and B paid"
    );
    assert!(
        engine.state.objects().get(attacker).is_none(),
        "attacker returned as cost"
    );
    let stack = engine.stack_objects();
    assert_eq!(stack.len(), 1);
    assert!(
        matches!(
            &engine.state.objects().get(stack[0]).unwrap().role,
            ObjectRole::StackAbility(_)
        ),
        "ability, not a cast"
    );
    driver.resolve(&mut engine);
    let ninja = object_in(&engine, None, ZoneKind::Battlefield, YURIKO);
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(ninja).unwrap().role else {
        panic!("Yuriko permanent")
    };
    assert!(permanent.tapped);
    let combat = engine.active_flow().combat.as_ref().expect("combat");
    assert!(
        combat
            .attackers
            .iter()
            .any(|entry| entry.attacker == ninja && entry.origin == AttackOrigin::PutAttacking)
    );
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 19);
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "combat damage triggers Yuriko"
    );
    driver.resolve(&mut engine);
    assert_eq!(
        engine.player(PlayerId(2)).unwrap().life.get(),
        18,
        "revealed one-mana card"
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .any(|object| engine.card_definition(*object) == Some(before))
    );
}

#[test]
fn commander_ninjutsu_from_command_and_hand_uses_the_same_ability_cost() {
    activate_and_check(true);
    activate_and_check(false);
}

#[test]
fn a_blocked_attacker_cannot_pay_commander_ninjutsu() {
    for command_zone in [true, false] {
        let (mut engine, mut driver, _attacker, source) = board(command_zone, true);
        let outcome = driver.submit(&mut engine, PlayerId(1), activation(source), String::new());
        assert!(
            matches!(outcome, MagicOutcome::Rejected(_)),
            "blocked attacker: {outcome:?}"
        );
    }
}
