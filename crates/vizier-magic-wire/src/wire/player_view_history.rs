//! History and same-export bindings belong to the containing `PlayerView`.
//! Only the transport supplies delivery; no decoder infers it from the payload.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::borrow::Cow;
use std::collections::BTreeMap;

use prost::Message;
use vizier_core::{ClientCommandId, DecisionId, EventSeq, PlayerId, StateRevision};
use vizier_magic::recipient::history::{
    HistoryFlowHandle, HistoryPosition, HistorySnapshotHandle, HistoryTurnHandle,
};
use vizier_magic::{
    AnalysisHandle, CalledCoinReceipt, CardPack, LibraryMillReceipt, MilledSelectionReceipt,
    ObjectCoinReceipt, ObjectCoinReceiptRow, PlayerView, PlayerViewDecisionScope,
    PlayerViewHistoryBatch, PlayerViewHistoryBoundary, PlayerViewHistoryEvidence,
    PlayerViewHistorySession, PlayerViewHistorySummary, PreparedPlayerViewHistory,
    RecipientCheckpoint, RecipientHistoryRebindRecord, SemanticSnapshotHandle, SemanticTurn,
};
use vizier_protocol::vizier::recipient::v1 as wire;

use super::super::recipient_history::{decode_batch, encode_admitted_batch, encode_checkpoint};
use super::super::recipient_knowledge::{
    decode_cursor, decode_scope, encode_position, encode_scope,
};
use super::super::{
    RecipientHistoryCodecError, decode_recipient_history_checkpoint, domain_codec,
    recipient_graph_ids,
};
use super::{CodecResult, PlayerViewCodecError as Error};

/// A decoded, transport-bound candidate, not yet admitted to a history owner.
/// Its graph becomes available only through a prepared admission guard.
#[derive(Debug)]
pub struct DecodedPlayerViewHistory {
    view: PlayerView,
    delivery: u64,
    boundary: PlayerViewHistoryBoundary,
    evidence: PlayerViewHistoryEvidence,
    summary: PlayerViewHistorySummary,
}

impl DecodedPlayerViewHistory {
    #[must_use]
    pub const fn boundary(&self) -> PlayerViewHistoryBoundary {
        self.boundary
    }

    /// Recover and stage this candidate without advancing the owner.
    /// # Errors
    /// Rejects invalid evidence, scope, delivery or graph reconciliation.
    pub fn prepare(
        self,
        session: &mut PlayerViewHistorySession,
    ) -> CodecResult<PreparedPlayerViewHistory<'_>> {
        session
            .prepare(
                self.view,
                self.delivery,
                self.boundary,
                self.evidence,
                self.summary,
            )
            .map_err(Error::History)
    }
}

pub(super) fn encode(value: &PlayerView) -> CodecResult<Option<Vec<u8>>> {
    if value.history_rebind().is_none() {
        return Ok(None);
    }
    let admitted = value
        .history_admission()
        .ok_or(Error::InvalidField("history.unadmitted"))?;
    let boundary = admitted.boundary();
    if boundary != PlayerViewHistoryBoundary::from_view(value, boundary.delivery)
        || value.history_rebind() != Some(admitted.rebind())
    {
        return Err(Error::InvalidField("history.boundary"));
    }
    let evidence = admitted.evidence();
    let message = wire::HistoryViewDelivery {
        schema_version: vizier_protocol::PLAYER_VIEW_HISTORY_CODEC_VERSION,
        boundary: Some(wire::HistoryViewBoundary {
            scope: Some(encode_scope(&boundary.stream)),
            projection_epoch: boundary.projection_epoch,
            delivery: boundary.delivery,
            revision: boundary.revision.0,
            projected_event: boundary.projected_event.0,
            decision: boundary.decision.map(|decision| wire::HistoryViewDecision {
                id: decision.id.0,
                revision: decision.revision.0,
                subject: decision.subject.0,
                authority: decision.authority.0,
            }),
            decision_parent: boundary.decision_parent.map(|id| id.0),
        }),
        rebind: Some(encode_rebind(admitted.rebind().record())),
        bootstrap: evidence
            .bootstrap
            .as_ref()
            .map(encode_checkpoint)
            .transpose()
            .map_err(Error::HistoryCodec)?,
        committed: evidence
            .committed
            .iter()
            .map(encode_batch)
            .collect::<CodecResult<_>>()?,
        pending: evidence.pending.as_ref().map(encode_batch).transpose()?,
        called_coin_receipt: evidence
            .called_coin_receipt
            .as_ref()
            .map(encode_called_coin)
            .transpose()?,
        milled_selection_receipt: evidence.milled_selection_receipt.as_ref().map(|row| {
            wire::MilledSelectionReceipt {
                stack_object: row.stack_object.0,
                player: row.player.0,
                arrivals: row.arrivals.iter().map(|handle| handle.0).collect(),
            }
        }),
        library_mill_receipt: evidence
            .library_mill_receipt
            .map(|row| wire::LibraryMillReceipt {
                stack_object: row.stack_object.0,
                player: row.player.0,
                creature: row.creature.0,
                visits: row.visits,
                arrivals: row.arrivals,
            }),
        object_coin_receipt: evidence.object_coin_receipt.as_ref().map(|receipt| {
            wire::ObjectCoinReceipt {
                stack_object: receipt.stack_object.0,
                player: receipt.player.0,
                flips: receipt
                    .flips
                    .iter()
                    .map(|flip| wire::ObjectCoinReceiptRow {
                        object: flip.object.0,
                        heads: flip.heads,
                    })
                    .collect(),
            }
        }),
        summary: match admitted.summary() {
            PlayerViewHistorySummary::Explicit => wire::HistoryViewSummary::Explicit,
            PlayerViewHistorySummary::Recover => wire::HistoryViewSummary::Recover,
        } as i32,
    };
    if message.encoded_len() > vizier_protocol::MAXIMUM_PLAYER_VIEW_HISTORY_BYTES {
        return Err(Error::TooLarge);
    }
    Ok(Some(message.encode_to_vec()))
}

fn encode_batch(value: &PlayerViewHistoryBatch) -> CodecResult<Vec<u8>> {
    encode_admitted_batch(value.header, &value.batch).map_err(Error::HistoryCodec)
}

fn encode_rebind(value: RecipientHistoryRebindRecord) -> wire::HistoryGraphRebind {
    let cursor = value.position.cursor.record();
    wire::HistoryGraphRebind {
        position: Some(wire::Cursor {
            scope: Some(encode_scope(&cursor.scope)),
            head: Some(encode_position(cursor.head)),
            last: cursor.last.map(encode_position),
        }),
        projection_epoch: value.position.projection_epoch,
        flow: value.flow.0,
        turns: value
            .turns
            .into_iter()
            .map(|(graph, stream)| wire::HistoryAnchorMapping {
                graph: graph.0,
                stream: stream.0,
            })
            .collect(),
        snapshots: value
            .snapshots
            .into_iter()
            .map(|(graph, stream)| wire::HistoryAnchorMapping {
                graph: graph.0,
                stream: stream.0,
            })
            .collect(),
    }
}

pub(super) fn recipient_for_encoding(
    value: &PlayerView,
) -> CodecResult<Cow<'_, RecipientCheckpoint>> {
    let recipient = value.recipient();
    if value
        .history_admission()
        .is_some_and(|history| history.summary() == PlayerViewHistorySummary::Recover)
    {
        let mut graph = recipient.graph().clone();
        graph.rules_history.clear();
        RecipientCheckpoint::new(
            recipient.knowledge().clone(),
            graph,
            recipient.rights().clone(),
        )
        .map(Cow::Owned)
        .map_err(|_| Error::InvalidField("history.omitted_graph"))
    } else {
        Ok(Cow::Borrowed(recipient))
    }
}

pub(super) fn decode_metadata(
    message: &wire::PlayerView,
    delivery: u64,
) -> CodecResult<wire::HistoryViewDelivery> {
    use vizier_protocol::FrameErrorKind;
    vizier_protocol::decode_player_view_history(message, Some(delivery))
        .map_err(|error| match error.kind {
            FrameErrorKind::FrameTooLarge => Error::TooLarge,
            FrameErrorKind::UnsupportedVersion => Error::UnsupportedVersion,
            FrameErrorKind::MalformedProtobuf => Error::Malformed,
            FrameErrorKind::CollectionTooLarge
            | FrameErrorKind::DuplicateKey
            | FrameErrorKind::EmptyCollection
            | FrameErrorKind::IncompatibleVersion
            | FrameErrorKind::InvalidActor
            | FrameErrorKind::InvalidAmount
            | FrameErrorKind::InvalidCombat
            | FrameErrorKind::InvalidCommandId
            | FrameErrorKind::InvalidCount
            | FrameErrorKind::InvalidCounter
            | FrameErrorKind::InvalidCursor
            | FrameErrorKind::InvalidDeckPreset
            | FrameErrorKind::InvalidError
            | FrameErrorKind::InvalidId
            | FrameErrorKind::InvalidLength
            | FrameErrorKind::InvalidLimits
            | FrameErrorKind::InvalidLobby
            | FrameErrorKind::InvalidPermanent
            | FrameErrorKind::InvalidPhaseStep
            | FrameErrorKind::InvalidPlayer
            | FrameErrorKind::InvalidRange
            | FrameErrorKind::InvalidReference
            | FrameErrorKind::InvalidResume
            | FrameErrorKind::InvalidResumeToken
            | FrameErrorKind::InvalidSequence
            | FrameErrorKind::InvalidShape
            | FrameErrorKind::InvalidStopProfile
            | FrameErrorKind::InvalidTerminal
            | FrameErrorKind::InvalidText
            | FrameErrorKind::InvalidValue
            | FrameErrorKind::InvalidYield
            | FrameErrorKind::InvalidYieldId
            | FrameErrorKind::MissingField
            | FrameErrorKind::StaleCursor
            | FrameErrorKind::UnknownEnum
            | FrameErrorKind::UnknownHandle
            | FrameErrorKind::WrongMatch => Error::InvalidField("history.boundary"),
        })?
        .ok_or(Error::MissingField("history"))
}

pub(super) fn decode_input(
    view: PlayerView,
    pack: &CardPack,
    delivery: u64,
    metadata: wire::HistoryViewDelivery,
) -> CodecResult<DecodedPlayerViewHistory> {
    let boundary = decode_boundary(
        metadata
            .boundary
            .ok_or(Error::MissingField("history.boundary"))?,
    )?;
    let rebind = metadata
        .rebind
        .ok_or(Error::MissingField("history.rebind"))?;
    let record = RecipientHistoryRebindRecord {
        position: HistoryPosition {
            cursor: decode_cursor(
                rebind
                    .position
                    .ok_or(Error::MissingField("history.rebind.position"))?,
            )
            .map_err(|error| Error::HistoryCodec(RecipientHistoryCodecError::Scope(error)))?,
            projection_epoch: rebind.projection_epoch,
        },
        flow: HistoryFlowHandle(rebind.flow),
        turns: rebind
            .turns
            .into_iter()
            .map(|m| (SemanticTurn(m.graph), HistoryTurnHandle(m.stream)))
            .collect::<BTreeMap<_, _>>(),
        snapshots: rebind
            .snapshots
            .into_iter()
            .map(|m| {
                (
                    SemanticSnapshotHandle(m.graph),
                    HistorySnapshotHandle(m.stream),
                )
            })
            .collect::<BTreeMap<_, _>>(),
    };
    let view = view
        .with_history_rebind_record(record)
        .map_err(Error::View)?;
    let evidence = PlayerViewHistoryEvidence {
        milled_selection_receipt: metadata
            .milled_selection_receipt
            .map(|row| {
                if row.arrivals.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
                    return Err(Error::TooLarge);
                }
                Ok(MilledSelectionReceipt {
                    stack_object: AnalysisHandle(row.stack_object),
                    player: PlayerId(row.player),
                    arrivals: row.arrivals.into_iter().map(AnalysisHandle).collect(),
                })
            })
            .transpose()?,
        library_mill_receipt: metadata.library_mill_receipt.map(|row| LibraryMillReceipt {
            stack_object: AnalysisHandle(row.stack_object),
            player: PlayerId(row.player),
            creature: AnalysisHandle(row.creature),
            visits: row.visits,
            arrivals: row.arrivals,
        }),
        called_coin_receipt: metadata
            .called_coin_receipt
            .map(decode_called_coin)
            .transpose()?,
        object_coin_receipt: metadata
            .object_coin_receipt
            .map(|receipt| {
                if receipt.flips.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
                    return Err(Error::TooLarge);
                }
                Ok(ObjectCoinReceipt {
                    stack_object: AnalysisHandle(receipt.stack_object),
                    player: PlayerId(receipt.player),
                    flips: receipt
                        .flips
                        .into_iter()
                        .map(|flip| ObjectCoinReceiptRow {
                            object: AnalysisHandle(flip.object),
                            heads: flip.heads,
                        })
                        .collect(),
                })
            })
            .transpose()?,
        bootstrap: metadata
            .bootstrap
            .as_ref()
            .map(|bytes| {
                decode_recipient_history_checkpoint(bytes, pack).map(|fold| fold.checkpoint())
            })
            .transpose()
            .map_err(Error::HistoryCodec)?,
        committed: metadata
            .committed
            .iter()
            .map(|bytes| decode_delivery(bytes, pack))
            .collect::<CodecResult<_>>()?,
        pending: metadata
            .pending
            .as_ref()
            .map(|bytes| decode_delivery(bytes, pack))
            .transpose()?,
    };
    let summary = match wire::HistoryViewSummary::try_from(metadata.summary) {
        Ok(wire::HistoryViewSummary::Explicit) => PlayerViewHistorySummary::Explicit,
        Ok(wire::HistoryViewSummary::Recover) => PlayerViewHistorySummary::Recover,
        Ok(wire::HistoryViewSummary::Unspecified) | Err(_) => {
            return Err(Error::InvalidField("history.summary"));
        }
    };
    Ok(DecodedPlayerViewHistory {
        view,
        delivery,
        boundary,
        evidence,
        summary,
    })
}

fn decode_delivery(bytes: &[u8], pack: &CardPack) -> CodecResult<PlayerViewHistoryBatch> {
    use vizier_magic::recipient::history::HistoryRecord;
    use vizier_magic::state::HistoryObservationKind as Kind;

    let (header, batch) = decode_batch(bytes).map_err(Error::HistoryCodec)?;
    // Recoverable summaries can be absent from the graph. Check even records
    // that a later turn in this delivery will retire before reconciliation.
    for record in &batch.records {
        let observed = match record {
            HistoryRecord::FlowOpened(_) => continue,
            HistoryRecord::Observed(observation) => &observation.kind,
        };
        let valid = match observed {
            Kind::Moved { change, .. } => change.valid_cast_names(pack.catalog()),
            Kind::Paired {
                actor_face,
                object_face,
                ..
            } => actor_face.valid_pair_face() && object_face.valid_pair_face(),
            Kind::NonlandPermanentLeft
            | Kind::SpellWarped
            | Kind::CombatEnded
            | Kind::Damage { .. }
            | Kind::LifeGained { .. }
            | Kind::Tallied { .. }
            | Kind::PermanentLeft { .. }
            | Kind::NonlandPermanentEntered { .. }
            | Kind::CardDiscarded { .. }
            | Kind::FriendlyTargeted { .. }
            | Kind::Happened { .. }
            | Kind::PermanentAcquired { .. }
            | Kind::CreatureDied { .. }
            | Kind::CardsDrawn { .. }
            | Kind::AbilityCostTapped { .. }
            | Kind::TurnBegan { .. }
            | Kind::Departed { .. } => true,
        };
        if !valid {
            return Err(Error::HistoryCodec(RecipientHistoryCodecError::Content));
        }
    }
    Ok(PlayerViewHistoryBatch { header, batch })
}

fn encode_called_coin(receipt: &CalledCoinReceipt) -> CodecResult<wire::CalledCoinReceipt> {
    let source = recipient_graph_ids::reference(&receipt.source).map_err(Error::Client)?;
    Ok(wire::CalledCoinReceipt {
        stack_object: receipt.stack_object.0,
        source: Some(domain_codec::encode_reference(&source)),
        player: receipt.player.0,
        wins: receipt.wins,
        last_call_heads: receipt.last_call_heads,
        last_landed_heads: receipt.last_landed_heads,
    })
}

fn decode_called_coin(receipt: wire::CalledCoinReceipt) -> CodecResult<CalledCoinReceipt> {
    let source = receipt
        .source
        .ok_or(Error::MissingField("history.called_coin.source"))?;
    let source = domain_codec::decode_reference(source).map_err(Error::Client)?;
    Ok(CalledCoinReceipt {
        stack_object: AnalysisHandle(receipt.stack_object),
        source: recipient_graph_ids::semantic_reference(&source).map_err(Error::Client)?,
        player: PlayerId(receipt.player),
        wins: receipt.wins,
        last_call_heads: receipt.last_call_heads,
        last_landed_heads: receipt.last_landed_heads,
    })
}

fn decode_boundary(value: wire::HistoryViewBoundary) -> CodecResult<PlayerViewHistoryBoundary> {
    Ok(PlayerViewHistoryBoundary {
        stream: decode_scope(value.scope.ok_or(Error::MissingField("history.scope"))?)
            .map_err(|error| Error::HistoryCodec(RecipientHistoryCodecError::Scope(error)))?,
        projection_epoch: value.projection_epoch,
        delivery: value.delivery,
        revision: StateRevision(value.revision),
        projected_event: EventSeq(value.projected_event),
        decision: value.decision.map(|d| PlayerViewDecisionScope {
            id: DecisionId(d.id),
            revision: StateRevision(d.revision),
            subject: PlayerId(d.subject),
            authority: PlayerId(d.authority),
        }),
        decision_parent: value.decision_parent.map(ClientCommandId),
    })
}
