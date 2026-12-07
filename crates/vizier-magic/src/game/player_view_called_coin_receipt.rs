//! One current authorized call, with a compact proof of its latest settled win.

use vizier_core::PlayerId;

use crate::game::resolution_evaluation::called_coins;
use crate::state::CalledCoinFlipEvent;
use crate::{
    AnalysisHandle, MagicEngine, PlayerView, PlayerViewHistoryError, SemanticObjectReference,
    SemanticValueChoiceSubject, ViewerProjection,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalledCoinReceipt {
    pub stack_object: AnalysisHandle,
    pub source: SemanticObjectReference,
    pub player: PlayerId,
    pub wins: u64,
    pub last_call_heads: Option<bool>,
    pub last_landed_heads: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedCalledCoinReceipt {
    receipt: CalledCoinReceipt,
}

impl AdmittedCalledCoinReceipt {
    pub(in crate::game) fn binds(
        &self,
        stack_object: AnalysisHandle,
        source: Option<SemanticObjectReference>,
        player: PlayerId,
        wins: u64,
    ) -> bool {
        self.receipt.stack_object == stack_object
            && Some(self.receipt.source) == source
            && self.receipt.player == player
            && self.receipt.wins == wins
    }
}

pub(super) fn admit(
    view: &PlayerView,
    receipt: Option<&CalledCoinReceipt>,
) -> Result<Option<AdmittedCalledCoinReceipt>, PlayerViewHistoryError> {
    let graph = view.recipient().graph();
    let choice = graph.pending_value_choice.as_ref();
    let wins = choice.and_then(|choice| choice.called_coin_wins);
    if receipt.is_none() && wins.is_none() {
        return Ok(None);
    }
    let (Some(wins), Some(receipt), Some(choice)) = (wins, receipt, choice) else {
        return Err(PlayerViewHistoryError::Pending);
    };
    if !graph.pending
        || choice.subject != SemanticValueChoiceSubject::Ability(receipt.stack_object)
        || source(view, receipt.stack_object) != Some(receipt.source)
        || choice.decision_player != receipt.player
        || view
            .decision_scope()
            .is_none_or(|scope| scope.subject != receipt.player)
        || choice.candidates != called_coins::CALLS
        || receipt.wins != wins
        || (wins != 0) != receipt.last_call_heads.is_some()
        || receipt.last_call_heads != receipt.last_landed_heads
    {
        return Err(PlayerViewHistoryError::Pending);
    }
    Ok(Some(AdmittedCalledCoinReceipt {
        receipt: receipt.clone(),
    }))
}

fn source(view: &PlayerView, handle: AnalysisHandle) -> Option<SemanticObjectReference> {
    let entry = view
        .recipient()
        .graph()
        .stack
        .iter()
        .find(|entry| entry.object == handle)?;
    entry.references.triggered.as_ref()?;
    entry.references.source
}

impl MagicEngine {
    pub(in crate::game) fn called_coin_receipt(
        &self,
        view: &PlayerView,
        projection: &ViewerProjection,
    ) -> Result<Option<CalledCoinReceipt>, PlayerViewHistoryError> {
        let invalid = PlayerViewHistoryError::Pending;
        let Some(choice) = view.recipient().graph().pending_value_choice.as_ref() else {
            return Ok(None);
        };
        let Some(wins) = choice.called_coin_wins else {
            return Ok(None);
        };
        if view.view().revision != self.state.revision
            || view.view().viewer != projection.viewer()
            || view.projection_epoch() != projection.epoch()
        {
            return Err(invalid);
        }
        let cursor = self.in_flight.as_ref().ok_or(invalid)?;
        let object = cursor.subject.object_opt().ok_or(invalid)?;
        let stack_object = projection
            .issued_handle(object)
            .map(AnalysisHandle)
            .ok_or(invalid)?;
        let flip = called_coins::verify_committed(self).map_err(|_| invalid)?;
        if choice.subject != SemanticValueChoiceSubject::Ability(stack_object)
            || wins != flip.map_or(0, |flip| flip.ordinal)
            || choice.decision_player != cursor.decision_player
        {
            return Err(invalid);
        }
        Ok(Some(CalledCoinReceipt {
            stack_object,
            source: source(view, stack_object).ok_or(invalid)?,
            player: cursor.decision_player,
            wins,
            last_call_heads: flip.map(|flip| flip.call_heads),
            last_landed_heads: flip.map(CalledCoinFlipEvent::heads),
        }))
    }
}
