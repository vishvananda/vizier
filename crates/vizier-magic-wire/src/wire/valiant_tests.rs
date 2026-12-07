use vizier_core::ObjectId;
use vizier_magic::state::{
    FlowId, HistoryFact, HistoryFactKind, HistorySpan, ObjectReference, RulesHistory, TurnId,
};

pub(crate) fn friendly_target_history_round_trips() {
    let mut history = RulesHistory::default();
    history.record(HistoryFact {
        flow: FlowId::from_parts(0, 1),
        turn: TurnId(2),
        span: HistorySpan::Turn,
        kind: HistoryFactKind::FriendlyTargeted {
            object: ObjectReference::Live(ObjectId::from_parts(1, 1)),
        },
    });
    assert_eq!(
        super::state::decode_rules_history(super::state::encode_rules_history(&history)).unwrap(),
        history
    );
    let visible = history.facts[0]
        .try_map(
            |_| {
                Ok::<_, ()>(crate::VisibleHistoryObject {
                    handle: Some(1),
                    card: None,
                })
            },
            |turn| Ok(turn.0),
            |_| Ok(()),
        )
        .unwrap();
    assert_eq!(
        super::client_history::decode_visible_history_fact(
            super::client_history::encode_visible_history_fact(&visible)
        )
        .unwrap(),
        visible
    );
}
