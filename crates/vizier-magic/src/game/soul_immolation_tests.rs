//! Soul Immolation announces one X for its printed blight cost and damage.
use super::test_support::{
    BEARS, CARDS, Driver, MOUNTAIN, node_fixture_pack, object_in, supported_source,
};
use crate::state::{MagicEventKind, ObjectRole, VariableId, ZoneKind};
use crate::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PendingVariableDecision,
    PuzzleCard, PuzzleSetup, VariableSelection,
};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, ObjectId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "338747e8-bed8-4e60-8b19-5c2b80799477";
const KEEPERS: &str = "6f2f4c31-74dc-4a52-96ad-94c3d51398d1";
const DREADMAW: &str = "08c7db90-c0cf-4482-b7ee-bb033e5996d2";
const SOUL: &str = r#"{"oracle_id":"338747e8-bed8-4e60-8b19-5c2b80799477","name":"Soul Immolation","layout":"normal","mana_cost":"{3}{R}{R}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, blight X. X can't be greater than the greatest toughness among creatures you control. (Put X -1/-1 counters on a creature you control.)\nSoul Immolation deals X damage to each opponent and each creature they control.","keywords":[]}"#;

fn line<'a>(source: &'a str, oracle: &str) -> &'a str {
    source
        .lines()
        .find(|line| line.contains(oracle))
        .expect("printed source")
}

fn game(keepers: bool, payer: bool) -> (MagicEngine, Driver) {
    let source = format!(
        "{}\n{}\n{}\n{}\n{}",
        SOUL,
        line(CARDS, MOUNTAIN),
        line(CARDS, BEARS),
        line(supported_source(), KEEPERS),
        line(supported_source(), DREADMAW)
    );
    let pack = node_fixture_pack(&source);
    let mut layout = vec![
        (SPELL, A, ZoneKind::Hand),
        (DREADMAW, B, ZoneKind::Battlefield),
        (BEARS, B, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Library),
        (MOUNTAIN, B, ZoneKind::Library),
    ];
    for _ in 0..5 {
        layout.push((MOUNTAIN, A, ZoneKind::Battlefield));
    }
    if keepers {
        layout.push((KEEPERS, A, ZoneKind::Battlefield));
    }
    if payer {
        layout.push((BEARS, A, ZoneKind::Battlefield));
    }
    let cards = layout
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed card"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xb4; 16]),
        [0xb4; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    for _ in 0..5 {
        let activation = engine.available_mana_abilities(A)[0];
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    (engine, driver)
}

fn controlled(engine: &MagicEngine, oracle: &str, player: PlayerId) -> ObjectId {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.controller(*object) == Some(player)
                && engine.card_definition(*object) == engine.card_pack().id_for_oracle(oracle)
        })
        .expect("controlled permanent")
}

fn announce(engine: &mut MagicEngine, driver: &mut Driver) -> PendingVariableDecision {
    let spell = object_in(engine, Some(A), ZoneKind::Hand, SPELL);
    let outcome = driver.submit(
        engine,
        A,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::SuspendedVariables(choice) = outcome else {
        panic!("X announcement: {outcome:?}")
    };
    choice
}

fn raw_x(choice: &PendingVariableDecision, value: i64) -> MagicCommand {
    MagicCommand::ChooseVariables {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        variables: vec![VariableSelection {
            variable: VariableId(0),
            value: value.into(),
        }],
    }
}

fn counter_events(engine: &MagicEngine, payer: ObjectId) -> usize {
    let kind = super::source_counter::kind_id(CounterKind::MinusOneMinusOne);
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter(|event| {
            if let MagicEventKind::ObjectCounterChanged {
                object,
                kind: actual,
                before,
                after,
                ..
            } = &event.kind
            {
                if *object == payer && *actual == kind {
                    assert_eq!((before.get(), after.get()), (0, 4));
                    return true;
                }
            }
            false
        })
        .count()
}

#[test]
fn maximum_uses_all_controlled_creatures_and_payment_commits_once() {
    let (mut engine, mut driver) = game(true, true);
    let keepers = controlled(&engine, KEEPERS, A);
    let payer = controlled(&engine, BEARS, A);
    let enemy = controlled(&engine, DREADMAW, B);
    let enemy_bears = controlled(&engine, BEARS, B);
    let choice = announce(&mut engine, &mut driver);
    assert_eq!(choice.variables[0].maximum.get(), 4);
    assert!(choice.choose_x(4_i64.into()).is_some());
    assert!(choice.choose_x(5_i64.into()).is_none());
    let bad = driver.submit(&mut engine, A, raw_x(&choice, 5), String::new());
    assert!(matches!(bad, MagicOutcome::Rejected(_)), "{bad:?}");
    assert_eq!(counter_events(&engine, payer), 0);
    let outcome = driver.submit(
        &mut engine,
        A,
        choice.choose_x(4_i64.into()).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("payment: {outcome:?}")
    };
    assert!(payment.sacrifices.contains(&payer));
    assert!(!payment.sacrifices.contains(&keepers));
    assert!(!payment.sacrifices.contains(&enemy));
    assert!(!payment.sacrifices.contains(&enemy_bears));
    for invalid in [keepers, enemy, enemy_bears] {
        let bad = driver.submit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: vec![invalid],
                },
            },
            String::new(),
        );
        assert!(matches!(bad, MagicOutcome::Rejected(_)), "{bad:?}");
        assert_eq!(counter_events(&engine, payer), 0);
    }
    let pay = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::AutoPay {
            sacrifices: vec![payer],
        },
    };
    driver.commit(&mut engine, A, pay.clone());
    assert_eq!(counter_events(&engine, payer), 1);
    assert_eq!(engine.player(A).unwrap().life.get(), 20);
    assert_eq!(engine.player(B).unwrap().life.get(), 20);
    let stale = driver.submit(&mut engine, A, pay, String::new());
    assert!(matches!(stale, MagicOutcome::Rejected(_)), "{stale:?}");
    assert_eq!(counter_events(&engine, payer), 1);
    driver.resolve(&mut engine);
    assert_eq!(counter_events(&engine, payer), 1);
    assert_eq!(engine.player(A).unwrap().life.get(), 20);
    assert_eq!(engine.player(B).unwrap().life.get(), 16);
    let ObjectRole::Permanent(friendly) = &engine.state.objects().get(keepers).unwrap().role else {
        panic!("friendly creature")
    };
    let ObjectRole::Permanent(opposing) = &engine.state.objects().get(enemy).unwrap().role else {
        panic!("opposing creature")
    };
    assert_eq!(friendly.damage.marked.get(), 0);
    assert_eq!(opposing.damage.marked.get(), 4);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(B)))
            .iter()
            .any(
                |object| engine.card_definition(*object) == engine.card_pack().id_for_oracle(BEARS)
            )
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
            .iter()
            .any(
                |object| engine.card_definition(*object) == engine.card_pack().id_for_oracle(SPELL)
            )
    );
}

#[test]
fn positive_x_is_refused_without_an_eligible_payer() {
    for keepers in [false, true] {
        let (mut engine, mut driver) = game(keepers, false);
        let choice = announce(&mut engine, &mut driver);
        assert!(choice.choose_x(1_i64.into()).is_none());
        let bad = driver.submit(&mut engine, A, raw_x(&choice, 1), String::new());
        assert!(matches!(bad, MagicOutcome::Rejected(_)), "{bad:?}");
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .is_empty()
        );
        assert_eq!(engine.player(A).unwrap().life.get(), 20);
        assert_eq!(engine.player(B).unwrap().life.get(), 20);
    }
}
