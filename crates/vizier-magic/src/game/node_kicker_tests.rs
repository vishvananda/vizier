//! Node casting retains the chosen kicker payment through resolution.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup, Target,
};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ROIL: &str = "6798163a-864f-4844-96b1-77585a7e7ab4";
const MOUNTAIN: &str = "00000000-0000-4000-8000-00000000be11";

#[test]
fn node_roil_eruption_selects_the_paid_branch() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Roil Eruption","layout":"normal","mana_cost":"{{1}}{{R}}","type_line":"Sorcery","oracle_text":"Kicker {{5}}\nRoil Eruption deals 3 damage to any target. If this spell was kicked, it deals 5 damage instead.","keywords":["Kicker"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Mountain","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":""}}"#
        ),
        ROIL, MOUNTAIN
    );
    for kicked in [false, true] {
        let pack = node_fixture_pack(&source);
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![
            place(ROIL, A, ZoneKind::Hand),
            place(MOUNTAIN, A, ZoneKind::Library),
            place(MOUNTAIN, B, ZoneKind::Library),
        ];
        cards.extend((0..7).map(|_| place(MOUNTAIN, A, ZoneKind::Battlefield)));
        let mut engine = MagicEngine::new_puzzle(
            MatchId([92; 16]),
            [92; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        for _ in 0..7 {
            let activation = *engine.available_mana_abilities(A).first().unwrap();
            driver.commit(
                &mut engine,
                A,
                MagicCommand::ActivateManaAbility { activation },
            );
        }
        let spell = object_in(&engine, Some(A), ZoneKind::Hand, ROIL);
        let MagicOutcome::Suspended(targets) = driver.submit(
            &mut engine,
            A,
            MagicCommand::CastSpell { object: spell },
            String::new(),
        ) else {
            panic!("target choice")
        };
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        let MagicOutcome::SuspendedPayment(mut payment) = driver.submit(
            &mut engine,
            A,
            targets.choose_single(Target::Player(B)).unwrap(),
            String::new(),
        ) else {
            panic!("payment")
        };
        if kicked {
            let MagicOutcome::SuspendedPayment(next) = driver.submit(
                &mut engine,
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Kick,
                },
                String::new(),
            ) else {
                panic!("kicker election")
            };
            payment = next;
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert_eq!(
            engine.player(A).unwrap().mana.len(),
            if kicked { 0 } else { 5 }
        );
        driver.resolve(&mut engine);
        assert_eq!(
            engine.player(B).unwrap().life.get(),
            if kicked { 15 } else { 17 }
        );
        assert_recipient_roots(&engine);
    }
}

#[test]
fn counted_entry_targets_an_opponent_and_binds_their_discard() {
    const RITUALIST: &str = "93e1d3a6-e12f-4a0a-be0f-fbf568d89f1a";
    const SWAMP: &str = "00000000-0000-4000-8000-00000000be12";
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Bloodhusk Ritualist","layout":"normal","mana_cost":"{{2}}{{B}}","type_line":"Creature — Vampire Shaman","power":"2","toughness":"2","oracle_text":"Multikicker {{B}}\nWhen this creature enters, target opponent discards a card for each time it was kicked.","keywords":["Multikicker"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Swamp","layout":"normal","type_line":"Basic Land — Swamp","oracle_text":""}}"#
        ),
        RITUALIST, SWAMP
    );
    for kicks in [0_u32, 1, 2, 4] {
        let pack = node_fixture_pack(&source);
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![
            place(RITUALIST, A, ZoneKind::Hand),
            place(SWAMP, A, ZoneKind::Library),
            place(SWAMP, B, ZoneKind::Library),
        ];
        cards.extend((0..7).map(|_| place(SWAMP, A, ZoneKind::Battlefield)));
        cards.extend((0..3).map(|_| place(SWAMP, B, ZoneKind::Hand)));
        let seed = 93 + u8::try_from(kicks).unwrap();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([seed; 16]),
            [seed; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        for _ in 0..(3 + kicks) {
            let activation = *engine.available_mana_abilities(A).first().unwrap();
            driver.commit(
                &mut engine,
                A,
                MagicCommand::ActivateManaAbility { activation },
            );
        }
        let spell = object_in(&engine, Some(A), ZoneKind::Hand, RITUALIST);
        let MagicOutcome::SuspendedPayment(mut payment) = driver.submit(
            &mut engine,
            A,
            MagicCommand::CastSpell { object: spell },
            String::new(),
        ) else {
            panic!("multikicker payment")
        };
        for _ in 0..kicks {
            let MagicOutcome::SuspendedPayment(next) = driver.submit(
                &mut engine,
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Kick,
                },
                String::new(),
            ) else {
                panic!("multikicker election")
            };
            payment = next;
        }
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        let target = engine
            .pending_target_decision()
            .expect("entry trigger target");
        assert_eq!((target.player, target.authority), (A, A));
        assert!(target.choose_single(Target::Player(A)).is_none());
        let target_answer = target.choose_single(Target::Player(B)).expect("opponent");
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(&mut engine, A, target_answer);

        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        let required = kicks.min(3);
        if required == 0 {
            assert!(engine.pending_object_group_decision().is_none());
        } else {
            let discard = engine
                .pending_object_group_decision()
                .expect("opponent discard");
            assert_eq!((discard.player, discard.authority), (B, B));
            assert_eq!((discard.minimum, discard.maximum), (required, required));
            assert_eq!(discard.candidates.len(), 3);
            assert!(discard.choose(vec![spell]).is_none());
            let selected = discard.candidates[..required as usize].to_vec();
            let retained = discard.candidates[required as usize..].to_vec();
            let answer = discard.choose(selected.clone()).expect("discard selection");
            driver.next_command = engine.pending_command_id().unwrap().0;
            driver.commit(&mut engine, B, answer);
            let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(B)));
            assert!(selected.iter().all(|card| !hand.contains(card)));
            assert!(retained.iter().all(|card| hand.contains(card)));
        }
        assert!(engine.stack_objects().is_empty());
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(B)))
                .len(),
            3 - required as usize,
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(B)))
                .len(),
            required as usize,
        );
    }
}
