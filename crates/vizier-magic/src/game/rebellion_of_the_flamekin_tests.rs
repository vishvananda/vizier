//! A printed clash followed by the printed Rebellion trigger.
use super::test_support::{BEARS, BOLT, CARDS, Driver, MOUNTAIN, object_in};
use crate::state::{ObjectRole, ZoneKind};
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice,
    PuzzleCard, PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};

const REBELLION: &str = "0e2a283b-c06a-4b54-a627-5b4959318b1a";
const RESEARCH: &str = "02f35851-c1be-4162-a6f8-7897325555a7";
const ISLAND: &str = "00000000-0000-4000-8000-00000000a111";

fn game(wins: bool) -> (MagicEngine, Driver) {
    let rebellion = r#"{"oracle_id":"0e2a283b-c06a-4b54-a627-5b4959318b1a","name":"Rebellion of the Flamekin","layout":"normal","mana_cost":"{3}{R}","type_line":"Kindred Enchantment — Elemental","oracle_text":"Whenever you clash, you may pay {1}. If you do, create a 3/1 red Elemental Shaman creature token. If you won, that token gains haste until end of turn. (This ability triggers after the clash ends.)"}"#;
    let research = r#"{"oracle_id":"02f35851-c1be-4162-a6f8-7897325555a7","name":"Research the Deep","layout":"normal","mana_cost":"{1}{U}","type_line":"Sorcery","oracle_text":"Draw a card. Clash with an opponent. If you win, return Research the Deep to its owner's hand. (Each clashing player reveals the top card of their library, then puts that card on their choice of the top or bottom. A player wins if their card had a greater mana value.)","keywords":["Clash"]}"#;
    let island = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a111","name":"Island","layout":"normal","type_line":"Basic Land — Island","mana_cost":"","oracle_text":"({T}: Add {U}.)","produced_mana":["U"]}"#;
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{rebellion}\n{research}\n{island}"))
        .expect("printed sources");
    let card = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("definition"),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(REBELLION, PlayerId(1), ZoneKind::Battlefield),
        card(RESEARCH, PlayerId(1), ZoneKind::Hand),
        card(ISLAND, PlayerId(1), ZoneKind::Battlefield),
        card(ISLAND, PlayerId(1), ZoneKind::Battlefield),
        card(MOUNTAIN, PlayerId(1), ZoneKind::Battlefield),
    ];
    let (ours, theirs) = if wins { (BEARS, BOLT) } else { (BOLT, BEARS) };
    cards.extend((0..4).map(|_| card(ours, PlayerId(1), ZoneKind::Library)));
    cards.extend((0..4).map(|_| card(theirs, PlayerId(2), ZoneKind::Library)));
    let engine = MagicEngine::new_puzzle(
        MatchId(*b"flamekin-clash01"),
        [13; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("game");
    (engine, Driver::new())
}

fn run(wins: bool, pay: bool) {
    let (mut engine, mut driver) = game(wins);
    let player = PlayerId(1);
    driver.enter_main(&mut engine);
    let island_definition = engine.card_pack().id_for_oracle(ISLAND);
    let islands = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| engine.card_definition(*id) == island_definition)
        .collect::<Vec<_>>();
    assert_eq!(islands.len(), 2);
    for island in islands {
        driver.commit(
            &mut engine,
            player,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: island,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
    let spell = object_in(&engine, Some(player), ZoneKind::Hand, RESEARCH);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: spell },
    );
    driver.pass_holder(&mut engine);
    let mut outcome = driver.pass_holder(&mut engine);
    let next = driver.next_command;
    driver.next_command = engine.pending_command_id().expect("clash continuation").0;
    for owner in [PlayerId(1), PlayerId(2)] {
        let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
            panic!("clash placement: {outcome:?}")
        };
        assert_eq!(choice.player, owner);
        assert_eq!((choice.minimum, choice.maximum), (0, 1));
        assert_eq!(choice.candidates.len(), 1);
        let expected = if (owner == player) == wins {
            BEARS
        } else {
            BOLT
        };
        assert_eq!(
            engine.card_definition(choice.candidates[0]),
            engine.card_pack().id_for_oracle(expected)
        );
        assert_eq!(
            engine.stack_objects().len(),
            1,
            "trigger waits for clash to finish"
        );
        outcome = driver.submit(
            &mut engine,
            owner,
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects: vec![],
            },
            String::new(),
        );
    }
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "completed clash: {outcome:?}"
    );
    driver.next_command = next;
    assert_eq!(engine.stack_objects().len(), 1, "one clash trigger");
    let before = engine.creatures().len();
    let mut pending = None;
    for _ in 0..4 {
        if let MagicOutcome::SuspendedPayment(payment) = driver.pass_holder(&mut engine) {
            pending = Some(payment);
            break;
        }
    }
    let payment = pending.expect("optional trigger payment");
    assert_eq!(payment.player, player);
    driver.next_command = engine.pending_command_id().expect("payment continuation").0;
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: if pay {
                ManaPaymentChoice::auto_pay()
            } else {
                ManaPaymentChoice::Cancel
            },
        },
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "payment result: {outcome:?}"
    );
    driver.next_command += 1;
    let tokens = engine.creatures();
    assert_eq!(tokens.len(), before + usize::from(pay));
    let mountain = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    let ObjectRole::Permanent(land) = &engine.state.objects().get(mountain).unwrap().role else {
        panic!("mountain")
    };
    assert_eq!(
        land.tapped, pay,
        "optional payment is paid only when chosen"
    );
    if pay {
        let token = *tokens.last().expect("Elemental Shaman");
        let current = engine
            .current_characteristics(token)
            .expect("token characteristics");
        assert_eq!(current.power.unwrap().get(), 3);
        assert_eq!(current.toughness.unwrap().get(), 1);
        driver.enter_attack_declaration(&mut engine);
        let attack = MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![token],
            defender: PlayerId(2),
            bands: Vec::new(),
        };
        let outcome = driver.submit(&mut engine, player, attack, String::new());
        assert_eq!(
            matches!(outcome, MagicOutcome::Committed(_)),
            wins,
            "only the winning clash grants haste: {outcome:?}"
        );
    }
}

#[test]
fn paid_trigger_grants_haste_only_if_the_controller_won_the_clash() {
    run(true, true);
    run(false, true);
}

#[test]
fn declining_the_trigger_payment_creates_no_token() {
    run(true, false);
    run(false, false);
}
