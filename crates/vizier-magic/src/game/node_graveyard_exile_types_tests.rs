//! Typed alternatives and unrestricted cards retain payer-owned graveyard boundaries.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HOST: &str = "00000000-0000-4000-8000-00000000e821";
const INSTANT: &str = "00000000-0000-4000-8000-00000000e822";
const SORCERY: &str = "00000000-0000-4000-8000-00000000e823";
const CREATURE: &str = "00000000-0000-4000-8000-00000000e824";

#[test]
fn payer_card_and_typed_alternatives_offer_only_legal_cards() {
    for any in [true, false] {
        let cost = if any {
            "a card"
        } else {
            "an instant or sorcery card"
        };
        let host = serde_json::json!({"oracle_id": HOST,"name":"Exile Choices","layout":"normal","type_line":"Creature — Human","mana_cost":"{0}","power":"1","toughness":"1","oracle_text":format!("{{0}}, Exile {cost} from your graveyard: You gain 1 life.")});
        let instant = serde_json::json!({"oracle_id":INSTANT,"name":"Instant Choice","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"You gain 1 life."});
        let sorcery = serde_json::json!({"oracle_id":SORCERY,"name":"Sorcery Choice","layout":"normal","type_line":"Sorcery","mana_cost":"{0}","oracle_text":"You gain 1 life."});
        let creature = serde_json::json!({"oracle_id":CREATURE,"name":"Creature Choice","layout":"normal","type_line":"Creature — Bear","mana_cost":"{0}","power":"1","toughness":"1","oracle_text":""});
        let pack = node_fixture_pack(&format!("{host}\n{instant}\n{sorcery}\n{creature}"));
        let cards = [
            (HOST, A, ZoneKind::Battlefield),
            (INSTANT, A, ZoneKind::Graveyard),
            (SORCERY, A, ZoneKind::Graveyard),
            (CREATURE, A, ZoneKind::Graveyard),
            (INSTANT, B, ZoneKind::Graveyard),
            (SORCERY, A, ZoneKind::Hand),
        ]
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([181; 16]),
            [181; 32],
            pack,
            &PuzzleSetup {
                life: [20; 2],
                cards,
            },
        )
        .unwrap();
        let source = object_in(&engine, None, ZoneKind::Battlefield, HOST);
        let instant = object_in(&engine, Some(A), ZoneKind::Graveyard, INSTANT);
        let sorcery = object_in(&engine, Some(A), ZoneKind::Graveyard, SORCERY);
        let creature = object_in(&engine, Some(A), ZoneKind::Graveyard, CREATURE);
        let enemy = object_in(&engine, Some(B), ZoneKind::Graveyard, INSTANT);
        let hand = object_in(&engine, Some(A), ZoneKind::Hand, SORCERY);
        let mut driver = Driver::new();
        let MagicOutcome::SuspendedPayment(payment) = driver.submit(
            &mut engine,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        ) else {
            panic!("payment choice")
        };
        assert!(payment.sacrifices.contains(&instant));
        assert!(payment.sacrifices.contains(&sorcery));
        assert_eq!(payment.sacrifices.contains(&creature), any);
        assert!(!payment.sacrifices.contains(&enemy));
        assert!(!payment.sacrifices.contains(&hand));
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        for bad in [enemy, hand] {
            let result = driver.submit(
                &mut engine,
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::AutoPay {
                        sacrifices: vec![bad],
                    },
                },
                String::new(),
            );
            assert!(matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
        }
        if !any {
            let result = driver.submit(
                &mut engine,
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::AutoPay {
                        sacrifices: vec![creature],
                    },
                },
                String::new(),
            );
            assert!(matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
        }
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: vec![sorcery],
                },
            },
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.player(A).unwrap().life.get(), 21);
        assert_recipient_roots(&engine);
    }
}
