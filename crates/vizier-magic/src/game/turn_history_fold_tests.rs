//! An unredacted test input adapter. It binds private evidence locally for the
//! committed-trace parity test; it grants no recipient disclosure or wire admission.
use crate::recipient::history::{
    HistoryBatch, HistoryCapabilities, HistoryFlowBaseline, HistoryFlowHandle,
    HistoryReconciliation, HistoryRecord, HistoryReference, HistorySnapshotHandle, HistoryStart,
    HistoryTurnHandle, RulesHistoryFold,
};
use crate::recipient::{ObservationCursor, ObservationHeader, Position, StreamScope};
use crate::state::{FlowId, HistoryObservation, MagicState, ObjectReference, RulesHistory, TurnId};
use std::collections::BTreeMap;
use std::convert::Infallible;
use vizier_core::{Hash256, PlayerId};

pub(super) struct ScopedHistory {
    fold: RulesHistoryFold,
    flow: FlowId,
    objects: BTreeMap<ObjectReference, HistoryReference>,
    turns: BTreeMap<TurnId, HistoryTurnHandle>,
    pending: Vec<HistoryRecord>,
}

impl ScopedHistory {
    pub(super) fn new(state: &MagicState) -> Self {
        let flow = state.active_flow_address().flow;
        let turn = state.active_instance().flows.get(flow).unwrap().turn.turn;
        let players = state
            .active_instance()
            .players
            .keys()
            .copied()
            .collect::<Vec<_>>();
        let cursor = ObservationCursor::new(
            StreamScope {
                session: [1; 16],
                recipient: PlayerId(1),
                rules: Hash256([2; 32]),
                content: Hash256([3; 32]),
                schema: 1,
            },
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        Self {
            fold: RulesHistoryFold::from_baselines(
                cursor,
                1,
                players.clone(),
                vec![HistoryFlowBaseline {
                    flow: HistoryFlowHandle(1),
                    turn: HistoryTurnHandle(1),
                    players,
                    capabilities: HistoryCapabilities::ALL,
                    start: HistoryStart::Game,
                }],
            )
            .unwrap(),
            flow,
            objects: BTreeMap::new(),
            turns: BTreeMap::from([(turn, HistoryTurnHandle(1))]),
            pending: Vec::new(),
        }
    }

    pub(super) fn observe(&mut self, observation: &HistoryObservation) {
        let expected_flow = self.flow;
        let objects = &mut self.objects;
        let turns = &mut self.turns;
        let mapped = observation
            .try_map(
                |object| Ok::<_, Infallible>(bind_object(objects, object)),
                |turn| Ok(bind_turn(turns, *turn)),
                |flow| {
                    assert_eq!(*flow, expected_flow);
                    Ok(HistoryFlowHandle(1))
                },
            )
            .unwrap();
        self.pending.push(HistoryRecord::Observed(mapped));
    }

    pub(super) fn commit(&mut self, expected: &RulesHistory) {
        let batch = HistoryBatch {
            projection_epoch: 1,
            records: std::mem::take(&mut self.pending),
        };
        let cursor = self.fold.cursor().record();
        let header = ObservationHeader::for_payload(cursor.scope, cursor.head, &batch).unwrap();
        self.fold.apply_batch(header, &batch).unwrap();
        // Expected summaries enter only the assertion, after folding primitives.
        // A reference missing from evidence is a binding error, not a new name.
        let facts = expected
            .facts
            .iter()
            .map(|fact| {
                fact.try_map(
                    |object| {
                        Ok::<_, Infallible>(
                            *self
                                .objects
                                .get(object)
                                .expect("reference observed in primitive evidence"),
                        )
                    },
                    |turn| {
                        Ok(*self
                            .turns
                            .get(turn)
                            .expect("turn observed in primitive evidence"))
                    },
                    |flow| {
                        assert_eq!(*flow, self.flow);
                        Ok(HistoryFlowHandle(1))
                    },
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            self.fold
                .reconcile(self.fold.position(), HistoryFlowHandle(1), &facts),
            Ok(HistoryReconciliation::Complete)
        );
    }
}

fn bind_object(
    objects: &mut BTreeMap<ObjectReference, HistoryReference>,
    object: &ObjectReference,
) -> HistoryReference {
    let next = objects.len() as u64 + 1;
    *objects
        .entry(object.clone())
        .or_insert_with(|| match object {
            ObjectReference::Live(_) => HistoryReference::Present(next),
            ObjectReference::LastKnown(_) => {
                HistoryReference::Snapshot(HistorySnapshotHandle(next))
            }
        })
}
fn bind_turn(turns: &mut BTreeMap<TurnId, HistoryTurnHandle>, turn: TurnId) -> HistoryTurnHandle {
    let next = HistoryTurnHandle(turns.len() as u64 + 1);
    *turns.entry(turn).or_insert(next)
}
