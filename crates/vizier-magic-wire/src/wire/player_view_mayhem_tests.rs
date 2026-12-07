//! Both issued recipients retain the exact discarded incarnation and payment.
use super::*;
use vizier_core::MatchId;
const SUBJECT: &str = "00000000-0000-4000-8000-000000018703";
const DEVICE: &str = "00000000-0000-4000-8000-000000018704";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn roundtrip(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let view = view_for(engine, viewer);
        let bytes = encode_player_view(&view).unwrap();
        let decoded = decode_player_view(&bytes, engine.card_pack()).unwrap();
        assert_eq!(view, decoded);
        assert_eq!(encode_player_view(&decoded).unwrap(), bytes);
    }
    let bytes = crate::encode_checkpoint_bytes(engine);
    let restored = crate::decode_checkpoint_bytes(&bytes, engine.card_pack().clone()).unwrap();
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
}
fn resolve(engine: &mut MagicEngine, command: &mut u64) {
    for _ in 0..12 {
        if engine.project(PlayerId(1)).stack.is_empty() {
            return;
        }
        let holder = engine.project(PlayerId(1)).priority.holder.unwrap();
        crate::legend_wire_support::commit(engine, holder, command, MagicCommand::PassPriority);
    }
    panic!("stack did not resolve");
}
pub(super) fn mayhem_views_roundtrip_through_discard_cast_payment_and_resolution() {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000018703","name":"Generic Mayhem Subject","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature","oracle_text":"Mayhem {G}","keywords":["Mayhem"],"power":"2","toughness":"2"}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000018704","name":"Generic Mayhem Discard Device","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Discard a card: This creature gets +0/+4 until end of turn.","power":"1","toughness":"1"}"#, "\n",
        r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#,
    )).unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (SUBJECT, ZoneKind::Hand),
            (DEVICE, ZoneKind::Battlefield),
            (FOREST, ZoneKind::Battlefield),
        ]
        .map(|(oracle, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId([187; 16]), [187; 32], pack.clone(), &setup).unwrap();
    roundtrip(&engine);
    let source =
        crate::legend_wire_support::objects_in(&engine, &pack, ZoneKind::Battlefield, DEVICE)[0];
    let hand = crate::legend_wire_support::objects_in(&engine, &pack, ZoneKind::Hand, SUBJECT)[0];
    let mut command = 1;
    let result = engine.submit(
        crate::legend_wire_support::meta(&engine, PlayerId(1), command),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::SuspendedPayment(pending) = result else {
        panic!("{result:?}");
    };
    roundtrip(&engine);
    let result = engine.submit(
        crate::legend_wire_support::decision_meta(&engine, PlayerId(1)),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(crate::PaymentSelection {
                sacrifices: vec![hand],
                ..Default::default()
            }),
        },
    );
    assert!(matches!(result, MagicOutcome::Committed(_)));
    command += 1;
    resolve(&mut engine, &mut command);
    roundtrip(&engine);
    let subject =
        crate::legend_wire_support::objects_in(&engine, &pack, ZoneKind::Graveyard, SUBJECT)[0];
    let result = engine.submit(
        crate::legend_wire_support::meta(&engine, PlayerId(1), command),
        MagicCommand::CastSpell { object: subject },
    );
    let MagicOutcome::SuspendedPayment(pending) = result else {
        panic!("{result:?}");
    };
    roundtrip(&engine);
    let result = engine.submit(
        crate::legend_wire_support::decision_meta(&engine, PlayerId(1)),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(crate::PaymentSelection {
                sources: vec![pending.sources[0]],
                ..Default::default()
            }),
        },
    );
    assert!(matches!(result, MagicOutcome::Committed(_)));
    command += 1;
    roundtrip(&engine);
    resolve(&mut engine, &mut command);
    roundtrip(&engine);
    assert_eq!(
        crate::legend_wire_support::objects_in(&engine, &pack, ZoneKind::Battlefield, SUBJECT)
            .len(),
        1
    );
}

// The external adapter ledger is pinned separately. Native PlayerView support
// above is complete; this keeps the adapter's actual missing evidence explicit.
pub(super) fn declare_external_discard_history_gaps(ledger: &mut serde_json::Value) {
    for message in [
        "vizier.mtg.v2.VisibleHistoryFact",
        "vizier.recipient.v1.HistoryObservation",
        "vizier.recipient.v1.HistoryFact",
    ] {
        ledger["messages"][message]["discarded"] = serde_json::json!(
            "gap: external evidence must identify the discarding player and exact new graveyard incarnation; a zone snapshot cannot establish discard provenance"
        );
    }
    ledger["messages"]["vizier.recipient.v1.HistoryDiscarded"] = serde_json::json!({
        "player": "gap: bind the public discarding player from actual discard evidence",
        "card": "gap: bind only the exact disclosed graveyard incarnation; never carry the fact to a physical successor"
    });
}
