use super::*;
use crate::state::{FlowId, HistoryFact, HistoryFactKind, HistorySpan, ObjectReference, TurnId};
pub(crate) fn discard_fact_roundtrips_in_authoritative_and_visible_history() {
    let fact = HistoryFact {
        flow: FlowId::from_parts(0, 1),
        turn: TurnId(2),
        span: HistorySpan::Turn,
        kind: HistoryFactKind::Discarded {
            player: vizier_core::PlayerId(1),
            card: ObjectReference::Live(vizier_core::ObjectId::from_parts(3, 1)),
        },
    };
    assert_eq!(
        state::rules_history::decode_fact(state::rules_history::encode_fact(&fact)).unwrap(),
        fact
    );
    let visible = crate::VisibleHistoryFact {
        flow: (),
        turn: 2,
        span: HistorySpan::Turn,
        kind: HistoryFactKind::Discarded {
            player: vizier_core::PlayerId(1),
            card: crate::VisibleHistoryObject {
                handle: Some(4),
                card: None,
            },
        },
    };
    assert_eq!(
        client_history::decode_visible_history_fact(client_history::encode_visible_history_fact(
            &visible
        ))
        .unwrap(),
        visible
    );
}
