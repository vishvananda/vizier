//! Void evidence uses the same permitted primitive fold and public codecs as other history.
use super::*;

pub(super) fn void_evidence_roundtrips_and_expires_for_both_recipients() {
    let pack = crate::wire::recipient_test_games::pack();
    for seat in [1, 2] {
        let mut native = fold(&pack, seat);
        let mut decoded = decode_recipient_history_checkpoint(
            &encode_recipient_history_checkpoint(&native).unwrap(),
            &pack,
        )
        .unwrap();
        let trace = batch(vec![
            observed(1, HistoryObservationKind::NonlandPermanentLeft),
            observed(1, HistoryObservationKind::SpellWarped),
        ]);
        let delta = bytes(&native, &trace);
        native.apply_batch(header(&native, &trace), &trace).unwrap();
        apply_recipient_history_batch(&delta, &mut decoded).unwrap();
        assert_eq!(native, decoded);
        let summary = decoded
            .complete_summary_at(decoded.position(), HistoryFlowHandle(1))
            .unwrap();
        assert_eq!(summary.facts.len(), 2);
        assert_eq!(summary.facts[0].kind, HistoryFactKind::NonlandPermanentLeft);
        assert_eq!(summary.facts[1].kind, HistoryFactKind::SpellWarped);
        let saved = encode_recipient_history_checkpoint(&decoded).unwrap();
        assert_eq!(
            decode_recipient_history_checkpoint(&saved, &pack).unwrap(),
            decoded
        );
        let turn = batch(vec![observed(
            2,
            HistoryObservationKind::TurnBegan {
                ending: HistoryTurnHandle(1),
                player: PlayerId(1),
            },
        )]);
        let delta = bytes(&decoded, &turn);
        apply_recipient_history_batch(&delta, &mut decoded).unwrap();
        assert!(
            decoded
                .complete_summary_at(decoded.position(), HistoryFlowHandle(1))
                .unwrap()
                .facts
                .iter()
                .all(|fact| !matches!(
                    fact.kind,
                    HistoryFactKind::NonlandPermanentLeft | HistoryFactKind::SpellWarped
                ))
        );
    }
}

pub(super) fn void_native_and_visible_fact_codecs_keep_unit_evidence_and_refuse_false() {
    use crate::wire::client_history;
    use vizier_magic::state::{FlowId, HistoryFact, HistorySpan, TurnId};

    for kind in [
        HistoryFactKind::NonlandPermanentLeft,
        HistoryFactKind::SpellWarped,
    ] {
        let fact = HistoryFact {
            flow: FlowId::from_parts(1, 1),
            turn: TurnId(2),
            span: HistorySpan::Turn,
            kind,
        };
        let encoded = crate::wire::encode_history_fact(&fact);
        assert_eq!(
            crate::wire::decode_history_fact(encoded.clone()).unwrap(),
            fact
        );
        let mut invalid = encoded;
        invalid.kind =
            Some(vizier_protocol::vizier::mtg::v2::history_fact::Kind::NonlandPermanentLeft(false));
        assert!(crate::wire::decode_history_fact(invalid).is_err());
        let visible = fact
            .try_map(
                |_| -> std::result::Result<vizier_magic::VisibleHistoryObject, ()> {
                    panic!("unit facts carry no identity")
                },
                |turn| Ok(turn.0),
                |_| Ok(()),
            )
            .unwrap();
        assert_eq!(
            client_history::decode_visible_history_fact(
                client_history::encode_visible_history_fact(&visible)
            )
            .unwrap(),
            visible
        );
    }
}
