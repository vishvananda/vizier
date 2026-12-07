use vizier_core::PlayerId;
use vizier_magic::state::{
    FlowId, HistoryFact, HistoryFactKind, HistorySpan, RulesHistory, TurnId,
};

pub(crate) fn entry_history_round_trips() {
    let mut history = RulesHistory::default();
    history.record(HistoryFact {
        flow: FlowId::from_parts(0, 1),
        turn: TurnId(2),
        span: HistorySpan::Turn,
        kind: HistoryFactKind::NonlandPermanentEntered {
            controller: PlayerId(1),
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

pub(crate) fn entry_fold_checkpoint_round_trips() {
    use vizier_core::Hash256;
    use vizier_magic::recipient::history::{
        HistoryCapabilities, HistoryCheckpoint, HistoryCoverage, HistoryFlowBaseline,
        HistoryFlowCheckpoint, HistoryFlowHandle, HistoryStart, HistoryTurnHandle,
        RulesHistoryFold,
    };
    use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use vizier_magic::state::{
        HistoryObservation, HistoryObservationKind, RULES_HISTORY_FAMILY_COUNT,
    };
    let pack = crate::CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let cursor = ObservationCursor::new(
        StreamScope {
            session: [57; 16],
            recipient: PlayerId(1),
            rules: pack.ruleset().hash(),
            content: pack.canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let baseline = HistoryFlowBaseline {
        flow: HistoryFlowHandle(1),
        turn: HistoryTurnHandle(1),
        players: vec![PlayerId(1), PlayerId(2)],
        capabilities: HistoryCapabilities::ALL,
        start: HistoryStart::Game,
    };
    let mut summary = RulesHistory::default();
    summary
        .observe(&HistoryObservation {
            flow: baseline.flow,
            turn: baseline.turn,
            kind: HistoryObservationKind::NonlandPermanentEntered {
                controller: PlayerId(2),
            },
        })
        .unwrap();
    let checkpoint = HistoryCheckpoint {
        cursor,
        projection_epoch: 7,
        players: baseline.players.clone(),
        flows: vec![HistoryFlowCheckpoint {
            baseline,
            coverage: [HistoryCoverage::Complete; RULES_HISTORY_FAMILY_COUNT],
            summary,
        }],
    };
    let fold = RulesHistoryFold::restore(checkpoint).unwrap();
    let bytes = super::recipient_history::encode_recipient_history_checkpoint(&fold).unwrap();
    let restored =
        super::recipient_history::decode_recipient_history_checkpoint(&bytes, &pack).unwrap();
    assert_eq!(restored, fold);
}
