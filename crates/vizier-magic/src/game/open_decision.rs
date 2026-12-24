//! The one choice or payment that the open command waits for.
//!
//! A submission reports a choice as its outcome, but a commit can also leave
//! one open, so a caller that drives a script reads it here after each step.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::in_flight::InFlightStage;
use super::{
    MagicEngine, MagicOutcome, PendingBasicLandTypeDecision, PendingComponentDecision,
    PendingDamageOrderDecision, PendingDiscardPlacementDecision, PendingManaAbilityDecision,
    PendingManaPaymentDecision, PendingModeDecision, PendingObjectChoiceDecision,
    PendingObjectGroupDecision, PendingProliferateDecision, PendingReplacementDecision,
    PendingTapStateDecision, PendingTargetDecision, PendingTextWordDecision,
    PendingTriggerOrderDecision, PendingValueDecision, PendingVariableDecision,
};
use crate::PendingVentureDecision;

/// An open decision of any kind.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenDecision {
    Targets(PendingTargetDecision),
    Modes(PendingModeDecision),
    Variables(PendingVariableDecision),
    Value(PendingValueDecision),
    ObjectChoice(PendingObjectChoiceDecision),
    ObjectGroup(PendingObjectGroupDecision),
    Payment(PendingManaPaymentDecision),
    TapState(PendingTapStateDecision),
    BasicLandType(PendingBasicLandTypeDecision),
    TextWord(PendingTextWordDecision),
    ManaAbility(PendingManaAbilityDecision),
    DamageOrder(PendingDamageOrderDecision),
    Replacement(PendingReplacementDecision),
    Proliferate(PendingProliferateDecision),
    Venture(PendingVentureDecision),
    Component(PendingComponentDecision),
    DiscardPlacement(PendingDiscardPlacementDecision),
    TriggerOrder(PendingTriggerOrderDecision),
}

impl OpenDecision {
    /// The decision that a suspended outcome carries.
    fn reported(outcome: MagicOutcome) -> Option<Self> {
        Some(match outcome {
            MagicOutcome::Suspended(value) => Self::Targets(value),
            MagicOutcome::SuspendedModes(value) => Self::Modes(value),
            MagicOutcome::SuspendedVariables(value) => Self::Variables(value),
            MagicOutcome::SuspendedValueChoice(value) => Self::Value(value),
            MagicOutcome::SuspendedObjectChoice(value) => Self::ObjectChoice(value),
            MagicOutcome::SuspendedObjectGroup(value) => Self::ObjectGroup(value),
            MagicOutcome::SuspendedPayment(value) => Self::Payment(value),
            MagicOutcome::SuspendedTapState(value) => Self::TapState(value),
            MagicOutcome::SuspendedBasicLandType(value) => Self::BasicLandType(value),
            MagicOutcome::SuspendedTextWord(value) => Self::TextWord(value),
            MagicOutcome::SuspendedManaAbility(value) => Self::ManaAbility(value),
            MagicOutcome::SuspendedDamageOrder(value) => Self::DamageOrder(value),
            MagicOutcome::SuspendedReplacement(value) => Self::Replacement(value),
            MagicOutcome::SuspendedProliferate(value) => Self::Proliferate(value),
            MagicOutcome::SuspendedVenture(value) => Self::Venture(value),
            MagicOutcome::SuspendedComponent(value) => Self::Component(value),
            MagicOutcome::SuspendedDiscardPlacement(value) => Self::DiscardPlacement(value),
            MagicOutcome::Committed(_)
            | MagicOutcome::Rejected(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::Faulted(_) => return None,
        })
    }
}

impl MagicEngine {
    /// The decision that the engine waits for, or none.
    #[doc(hidden)]
    #[must_use]
    pub fn open_decision(&self) -> Option<OpenDecision> {
        let cursor = self.in_flight.as_ref()?;
        match &cursor.stage {
            InFlightStage::ValueChoice { .. } | InFlightStage::CoinFlipDecision { .. } => {
                self.pending_value_decision().map(OpenDecision::Value)
            }
            InFlightStage::EntryValues(_) => self
                .pending_entry_value_decision()
                .and_then(OpenDecision::reported),
            InFlightStage::TriggerOrder { .. } => self
                .pending_trigger_order_decision()
                .map(OpenDecision::TriggerOrder),
            InFlightStage::Modes { .. } => self.pending_mode_decision().map(OpenDecision::Modes),
            InFlightStage::Variables { .. } => self
                .pending_variable_decision()
                .map(OpenDecision::Variables),
            InFlightStage::Targets { .. } | InFlightStage::PlayerChoice { .. } => {
                self.pending_target_decision().map(OpenDecision::Targets)
            }
            InFlightStage::ObjectChoice { .. } => self
                .pending_object_choice_decision()
                .map(OpenDecision::ObjectChoice),
            InFlightStage::TapStateChoice { target, .. } => {
                Some(OpenDecision::TapState(PendingTapStateDecision {
                    id: cursor.decision,
                    player: cursor.decision_player,
                    authority: self.decision_authority(cursor.decision_player)?,
                    source: cursor.subject.object(),
                    target: *target,
                    expected_revision: cursor.decision_revision,
                }))
            }
            InFlightStage::TextWordChoice { .. } => {
                self.pending_text_word().map(OpenDecision::TextWord)
            }
            InFlightStage::ManaAbilityChoice { .. } => {
                super::forced_mana_transfer::pending(self).map(OpenDecision::ManaAbility)
            }
            InFlightStage::DamageOrder { .. } => {
                self.pending_damage_order().map(OpenDecision::DamageOrder)
            }
            InFlightStage::ReplacementChoice { .. } => self
                .pending_replacement_decision()
                .map(OpenDecision::Replacement),
            InFlightStage::ObjectGroupChoice { .. } => self
                .pending_object_group_decision()
                .map(OpenDecision::ObjectGroup),
            InFlightStage::VentureChoice { .. } => {
                self.pending_venture_decision().map(OpenDecision::Venture)
            }
            InFlightStage::ProliferateChoice { .. } => self
                .pending_proliferate_decision()
                .map(OpenDecision::Proliferate),
            InFlightStage::ComponentChoice {
                source, candidates, ..
            } => Some(OpenDecision::Component(PendingComponentDecision {
                id: cursor.decision,
                player: cursor.decision_player,
                authority: self.decision_authority(cursor.decision_player)?,
                source: *source,
                expected_revision: cursor.decision_revision,
                candidates: candidates.clone(),
            })),
            InFlightStage::DiscardPlacementChoice { .. } => self
                .pending_discard_placement_decision()
                .map(OpenDecision::DiscardPlacement),
            InFlightStage::Payment(_) => self.pending_payment().map(OpenDecision::Payment),
        }
    }
}
