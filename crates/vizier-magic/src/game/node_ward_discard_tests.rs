//! Ward's discard payment belongs to the targeting object's controller.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{DiscardCause, MagicEventKind, ObjectRole, ZoneKind, ZoneMoveReason};
use crate::{MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};

const WARD: &str = "00000000-0000-4000-8000-00000000e931";
const BOLT: &str = "00000000-0000-4000-8000-00000000e932";
const CARD: &str = "00000000-0000-4000-8000-00000000e933";
const MAD: &str = "00000000-0000-4000-8000-00000000e934";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn game(payment: Option<&str>) -> (MagicEngine, Driver, vizier_core::ObjectId) {
    let ward = serde_json::json!({"oracle_id":WARD,"name":"Generic Ward Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"4","oracle_text":"Ward—Discard a card.","keywords":["Ward"]});
    let bolt = serde_json::json!({"oracle_id":BOLT,"name":"Generic Ward Bolt","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Generic Ward Bolt deals 2 damage to target creature.","keywords":[]});
    let card = serde_json::json!({"oracle_id":CARD,"name":"Generic Ward Card","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}.","keywords":[]});
    let mad = serde_json::json!({"oracle_id":MAD,"name":"Generic Ward Madness","layout":"normal","mana_cost":"{1}","type_line":"Instant","oracle_text":"Draw a card.\nMadness {0}","keywords":["Madness"]});
    let pack = node_fixture_pack(&format!("{ward}\n{bolt}\n{card}\n{mad}"));
    let card = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(WARD, B, ZoneKind::Battlefield),
        card(BOLT, A, ZoneKind::Hand),
        card(CARD, B, ZoneKind::Hand),
    ];
    if let Some(id) = payment {
        cards.push(card(id, A, ZoneKind::Hand));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xe9; 16]),
        [0xe9; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let target = object_in(&engine, None, ZoneKind::Battlefield, WARD);
    let bolt = object_in(&engine, Some(A), ZoneKind::Hand, BOLT);
    driver.cast_target(&mut engine, A, bolt, Target::Object(target));
    (engine, driver, target)
}

#[test]
fn discard_ward_payment_decline_empty_and_madness() {
    for (payment, pay) in [
        (Some(CARD), true),
        (Some(CARD), false),
        (None, false),
        (Some(MAD), true),
    ] {
        let (mut engine, mut driver, target) = game(payment);
        driver.checkpoint(&engine);
        let mut made_choice = false;
        for _ in 0..12 {
            if engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .is_empty()
            {
                break;
            }
            match driver.pass_holder(&mut engine) {
                MagicOutcome::SuspendedObjectChoice(decision) => {
                    assert_eq!(decision.player, A);
                    assert_eq!(decision.candidates.len(), 1);
                    assert_eq!(
                        engine.card_definition(decision.candidates[0]),
                        Some(engine.card_pack().id_for_oracle(payment.unwrap()).unwrap())
                    );
                    let payer = engine.semantic_reference_graph(A).unwrap();
                    let opponent = engine.semantic_reference_graph(B).unwrap();
                    assert!(payer.pending_object_choice.is_some());
                    assert!(opponent.pending_object_choice.is_none());
                    assert_recipient_roots(&engine);
                    driver.checkpoint(&engine);
                    let answer = if pay {
                        decision.choose(decision.candidates[0]).unwrap()
                    } else {
                        decision.cancel()
                    };
                    driver.commit(&mut engine, A, answer);
                    made_choice = true;
                    assert_recipient_roots(&engine);
                    if payment == Some(MAD) {
                        break;
                    }
                }
                MagicOutcome::Committed(_) => {}
                other => panic!("ward: {other:?}"),
            }
        }
        assert_eq!(made_choice, payment.is_some());
        if pay {
            assert!(engine.batches().iter().flat_map(|batch| &batch.events).any(|event| matches!(&event.kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.iter().any(|transition| transition.reason == ZoneMoveReason::Discard(DiscardCause::Cost)))));
        }
        if payment == Some(MAD) {
            object_in(&engine, None, ZoneKind::Exile, MAD);
        } else {
            let ObjectRole::Permanent(permanent) =
                &engine.state.objects().get(target).unwrap().role
            else {
                panic!("ward subject")
            };
            assert_eq!(permanent.damage.marked.get(), if pay { 2 } else { 0 });
        }
    }
}
