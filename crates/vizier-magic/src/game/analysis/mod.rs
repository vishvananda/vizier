//! Independent, query-only interpretation of a restricted public observation.

pub(in crate::game) mod direct_search;
mod direct_step_actions;
mod export;
mod fixed_damage_profile;
mod hypothetical;
mod materialize;
mod position;
mod profile;
#[cfg(any(debug_assertions, feature = "performance-harness"))]
mod recipient_audit;
mod recipient_controlled_mana;
#[cfg(test)]
mod recipient_multi_mana_tests;
mod recipient_ordered_payment;
pub use recipient_controlled_mana::quote_controlled_mana_refusal;
mod recipient_payment;
mod recipient_payment_budget;
mod recipient_payment_choices;
mod recipient_restricted_mana;
pub use recipient_ordered_payment::{
    RecipientOrderedManaPayment, quote_ordered_resolution_mana_payment,
    supports_ordered_resolution_mana_payment,
};
pub use recipient_restricted_mana::{
    QuotedFloatingManaAssignment, quote_floating_mana_assignments,
    quote_restricted_mana_conversions,
};
mod recipient_payment_comparison;
mod recipient_payment_position;
use recipient_payment_position::{PaymentPosition, PaymentTransition};
mod recipient_payment_prefix;
mod recipient_payment_root;
pub use recipient_payment_root::{
    RecipientPaymentFacts, RecipientPaymentFactsSource, RecipientPaymentRoot,
};
#[cfg(test)]
mod recipient_payment_departed_source_tests;
#[cfg(test)]
mod recipient_payment_prefix_tests;
#[cfg(test)]
mod recipient_phyrexian_payment_tests;
pub use recipient_payment_prefix::{
    RecipientPaymentDraft, RecipientPaymentPick, RecipientPaymentPickQuote, RecipientPaymentPrefix,
    RecipientProspectiveManaPick, RecipientResolutionManaPayment,
    plan_recipient_payment_with_draft, plan_recipient_payment_with_mana_choices,
    plan_recipient_payment_with_picks, plan_recipient_payment_with_triggered_mana,
    prepare_recipient_payment_prefix, prepare_recipient_payment_prefix_with_counters,
    prepare_recipient_payment_prefix_with_prospective, quote_recipient_phyrexian_payment,
    quote_recipient_resolution_mana_payment, recipient_cumulative_payment_available,
};
#[cfg(test)]
mod ravenous_tests;
mod recipient_preparation;
#[cfg(test)]
mod recipient_preparation_tests;
#[cfg(test)]
mod recipient_preview_metadata_tests;
mod recipient_preview_projection;
#[cfg(test)]
mod recipient_variable_payment_tests;
pub use recipient_preparation::{
    RecipientCardResources, RecipientPermanentResources, RecipientPlayerResources,
    RecipientPreparation, RecipientPreparedMana, RecipientPreparedOffer, RecipientResourcePreview,
    RecipientZoneResources, prepare_recipient_interactions,
};
mod rules_profile;
pub use recipient_payment::{
    PaymentOpportunities, PaymentOutcomeScope, PaymentPlanningLimits, RecipientPaymentPlan,
    RecipientPaymentReport, plan_recipient_payment, preview_recipient_payment,
};
mod semantic_activation;
mod semantic_announcement_visibility;
mod semantic_announcements;
mod semantic_attraction;
mod semantic_choices;
mod semantic_commander;
mod semantic_companion;
mod semantic_component_choices;
mod semantic_costs;
mod semantic_counters;
pub use semantic_companion::SemanticComponentReference;
mod semantic_designations;
pub use semantic_draw_cast_source::SemanticDrawCastSource;
use semantic_references::dungeon::draw_cast as semantic_draw_cast_source;
mod semantic_discard_placement_choices;
mod semantic_effect_copy_entry;
mod semantic_entry_selection;
mod semantic_hidden_hand;
mod semantic_history;
mod semantic_incarnations;
mod semantic_intrinsic_costs;
mod semantic_locations;
mod semantic_mana_choices;
mod semantic_materialize;
mod semantic_named_conjure;
mod semantic_object_choices;
mod semantic_payment_choices;
mod semantic_position;
mod semantic_prepared;
mod semantic_proliferate_choices;
mod semantic_references;
pub use semantic_attraction::SemanticAttractionLights;
pub use semantic_commander::SemanticCommanderComponent;
pub use semantic_references::{
    SemanticDeathAnswer, SemanticDeathOption, SemanticDestructionProtectionAnswer,
    SemanticDestructionProtectionOption, SemanticPendingDeathReplacement,
    SemanticPendingDestructionProtection, SemanticPendingLifeGainReplacement,
};
mod semantic_replacement_choices;
mod semantic_scheduled_cards;
mod semantic_value_choices;
pub(in crate::game) use semantic_references::projected_graph;
mod semantic_relations;
mod semantic_representation;
mod semantic_scalar_choices;
mod semantic_snapshot_characteristics;
mod semantic_trigger_payload;
mod semantic_triggers;
mod simulation;
mod simulation_ability;
mod simulation_ability_stack_root;
mod simulation_action_sources;
mod simulation_actions;
mod simulation_decisions;
mod simulation_inherent;
mod simulation_phyrexian_payment;
mod simulation_triggered_mana;
pub use simulation_decisions::{
    MAX_DECISION_STEPS, SimulationDecision, SimulationDecisionEdge, SimulationDecisions,
};
mod simulation_activation_root;
mod simulation_admission;
pub(super) mod simulation_attack_defenders;
mod simulation_bindings;
mod simulation_block_status_root;
mod simulation_choice_actions;
mod simulation_cleanup_root;
mod simulation_combat_actions;
mod simulation_combat_root;
mod simulation_completion;
mod simulation_damage_root;
mod simulation_evaluation;
mod simulation_hash;
mod simulation_inventory;
mod simulation_mana;
mod simulation_mana_root;
mod simulation_memory;
mod simulation_opening_root;
mod simulation_past_root;
mod simulation_past_spells_root;
mod simulation_payment_groups;
mod simulation_payment_root;
mod simulation_planning;
mod simulation_position;
mod simulation_prompt_actions;
mod simulation_root;
mod simulation_spell_mana;
mod simulation_spell_stack_root;
mod simulation_stack_root;
mod simulation_target_outcome;
#[cfg(test)]
mod simulation_target_outcome_tests;
#[cfg(test)]
mod simulation_tests;
mod targeted_spell_profile;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod validation_tests;

use vizier_core::{Hash256, PlayerId};

use super::{AnalysisHandle, AnalysisPermanent, AnalysisPlayer, AnalysisZone};

pub use hypothetical::{HypotheticalPosition, MANA_KINDS, SimulationTransition};
pub use position::ObservedCombatPosition;
pub use semantic_activation::{LocalActivatedAnnouncement, SemanticActivatedAnnouncement};
pub use semantic_announcements::{
    SemanticAnnouncementChoices, SemanticDivision, SemanticSplicedText,
};
pub use semantic_choices::{
    SemanticDecisionAnswer, SemanticDecisionKind, SemanticPaymentAnswer, SemanticTargetGroup,
};
pub use semantic_costs::SemanticPaymentEvent as SemanticEvent;
pub use semantic_costs::{SemanticCostSource, SemanticPaidCost, SemanticPaymentEvent};
pub use semantic_designations::{
    SemanticDesignation, SemanticDesignationHandle, SemanticDuration, SemanticStoredValue,
};
pub use semantic_history::{
    SemanticHistory, SemanticPermanentState, SemanticTimestamp, SemanticTurn,
};
pub use semantic_incarnations::{SemanticIncarnation, SemanticPastIncarnationHandle};
pub use semantic_locations::{
    SemanticContainer, SemanticContainerHandle, SemanticLocation, SemanticLocationBindings,
    SemanticLocations, SemanticRegion, SemanticRegionHandle,
};
pub mod fault_capture;
pub use semantic_mana_choices::SemanticManaAbility;
pub use semantic_position::{SemanticPosition, SemanticTransition};
pub use semantic_references::{
    MAX_SEMANTIC_SEARCH_WORLDS, RecipientHypothesisSource, SemanticSearchRequest,
    semantic_belief_search, semantic_belief_search_evaluated, semantic_belief_search_with,
    set_adaptive_worlds, set_null_world,
};
pub use semantic_references::{
    ObjectPlacement, RecipientCardConstraints, SemanticAbilityHandle, SemanticAbilitySnapshot,
    SemanticConcealedDiscardPlacement, SemanticConcealedGroupAnswer, SemanticEffectBinder,
    SemanticEffectHandle, SemanticEffectKind, SemanticEffectState, SemanticHiddenCardSlot,
    SemanticHiddenRights, SemanticHistoryFact, SemanticManaUnit, SemanticOpeningEmblem,
    SemanticParticipation, SemanticPlayerState, SemanticPriorityState, SemanticRelation,
    SemanticRootHypothesis, SemanticTurnUsage, SemanticZoneState, hidden_zone_allocation_support,
    recipient_card_constraints, reconstruct_ability_occurrence, reconstruct_effects,
    reconstruct_object_placement, reconstruct_rules_history, reconstruct_triggered_occurrence,
    sample_root_hypothesis,
};
pub use semantic_references::{
    SemanticAssistManaWindows, SemanticBandHandle, SemanticCallerFrame, SemanticClashCard,
    SemanticCombatDamageChoice, SemanticCombatDeclaration, SemanticCombatHandle,
    SemanticCombatState, SemanticComponentChoiceOrigin, SemanticConcealedProgress,
    SemanticConcealedReference, SemanticCounterAdjustmentProgress, SemanticCounterChoiceProgress,
    SemanticCounterOffer, SemanticDamageOrderOption, SemanticDamageOrderSubject,
    SemanticDamageShare, SemanticDecisionControl, SemanticDiscardPlacementOrigin,
    SemanticDrawReplacementAnswer, SemanticEffectManaOffer, SemanticEntryValue, SemanticHandCard,
    SemanticInherentAnnouncement, SemanticInspectedCard, SemanticLibraryCastSource,
    SemanticNamedConjureKnowledge, SemanticNamedConjuredCard, SemanticObjectChoiceOrigin,
    SemanticObjectReference, SemanticObjectReferences, SemanticObjectState,
    SemanticPaymentTriggeredMana, SemanticPendingClash, SemanticPendingCleanupDiscard,
    SemanticPendingCoinFlip, SemanticPendingComponentChoice, SemanticPendingConstrainedUntap,
    SemanticPendingDamageOrder, SemanticPendingDiscardPlacement, SemanticPendingDrawReplacement,
    SemanticPendingEntryValues, SemanticPendingLegendRule, SemanticPendingManaAbilityChoice,
    SemanticPendingModes, SemanticPendingObjectChoice, SemanticPendingObjectGroup,
    SemanticPendingOpeningBottom, SemanticPendingOptionalUntap, SemanticPendingPayment,
    SemanticPendingProliferate, SemanticPendingPublicLibraryPiles, SemanticPendingSubject,
    SemanticPendingTapState, SemanticPendingTargetGroup, SemanticPendingTargets,
    SemanticPendingTextWord, SemanticPendingTriggerOrder, SemanticPendingTurnReplacement,
    SemanticPendingValueChoice, SemanticPendingVariables, SemanticPendingVoting,
    SemanticPriorDiscardPlacement, SemanticPriorObjectGroup, SemanticQueuedTrigger,
    SemanticRecordedDamage, SemanticRecordedRecipient, SemanticRecordedTarget,
    SemanticRecordedValue, SemanticReferenceGraph, SemanticReferenceTarget,
    SemanticResolutionProgress, SemanticResolvingReference, SemanticRevealedDrawCard,
    SemanticScalarPlayerIteration, SemanticScalarQueryObservation, SemanticScenarioCard,
    SemanticSelectedManaSource, SemanticSnapshotHandle, SemanticSnapshotIdentity,
    SemanticStackReferences, SemanticSuspendedManaAbility, SemanticTargetChoicePurpose,
    SemanticTimeTravelProgress, SemanticTopology, SemanticTriggeredManaSelection,
    SemanticTurnState, SemanticValueChoiceSubject, SemanticVisibleHandCard, SemanticVoteAnswer,
    SemanticVotingPayoff, SemanticVotingSubject, VotingPayoffStage, perpetual_row_admitted,
};
pub use semantic_references::{
    SemanticCompletedSacrificeSlot, SemanticDungeonProgress, SemanticDungeonVisit,
    SemanticPendingVenture,
};
pub use semantic_relations::SemanticRelationSnapshot;
pub use semantic_representation::{
    SemanticCardRepresentation, SemanticMaskMana, SemanticOpaqueFaceDown,
    SemanticRepresentationComponent, SemanticRowRepresentation,
};
pub use semantic_trigger_payload::{
    LocalPendingTrigger, LocalTriggeredAnnouncement, SemanticTriggerCapture,
    SemanticTriggeredAnnouncement,
};
pub use semantic_triggers::{SemanticTriggerHandle, SemanticTriggerOccurrences};
pub use simulation::*;
pub use simulation_ability::*;
pub use simulation_action_sources::{SimulationCastSource, SimulationTargetPlayer};
pub use simulation_actions::{
    MAX_SIMULATION_ACTIONS, SimulationAction, SimulationActionKind, SimulationActions,
    SimulationDamage, SimulationTarget,
};
pub use simulation_admission::SimulationAdmissionReport;
pub use simulation_completion::SimulationHorizonCompletion;
pub(in crate::game) use simulation_evaluation::evaluation_permanents_with;
pub(crate) use simulation_evaluation::visit_material_board;
pub use simulation_evaluation::{
    EvaluationCreature, EvaluationKeyword, EvaluationKeywords, EvaluationPermanent,
    EvaluationPermanentKind, SimulationEvaluationObservation,
};
pub use simulation_payment_groups::{SimulationBasicPaymentGroup, SimulationBasicPaymentOptions};
pub use simulation_planning::SimulationHorizonCost;
pub use simulation_position::ObservedSimulationPosition;
pub use simulation_root::SimulationRoot;

pub const MAX_COMBAT_ANALYSIS_PERMANENTS: usize = 256;
pub const MAX_COMBAT_ANALYSIS_ZONES: usize = 16;
pub const MAX_COMBAT_ANALYSIS_CARDS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatAnalysisProfileId {
    PrintedCombatV1,
    Unsupported,
}

/// Unordered, snapshot-scoped facts for pairwise blocking only. Hidden zones
/// remain genuinely unknown; this value cannot initialize ordinary commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatAnalysisObservation {
    pub profile: CombatAnalysisProfileId,
    pub cardpack_hash: Hash256,
    pub viewer: PlayerId,
    pub players: Vec<AnalysisPlayer>,
    pub battlefield: Vec<AnalysisPermanent>,
    pub zones: Vec<AnalysisZone>,
}

impl CombatAnalysisObservation {
    pub const SCHEMA_VERSION: u32 = 2;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatBlockQuery {
    pub blocker: AnalysisHandle,
    pub attacker: AnalysisHandle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatAnalysisReason {
    UnsupportedProfile,
    UnknownIdentity,
    IncompletePublicFacts,
    InvalidHandle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatQueryResult {
    Exact(bool),
    Indeterminate(CombatAnalysisReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatAnalysisError {
    UnsupportedProfile,
    CardpackMismatch,
    InvalidViewer,
    InvalidPlayers,
    InvalidHandle,
    InvalidFacts,
    LimitExceeded,
}

impl std::fmt::Display for CombatAnalysisError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "invalid combat analysis observation: {self:?}")
    }
}
impl std::error::Error for CombatAnalysisError {}

mod attack_defenders;
mod scripted_action;
mod scripted_prompt;
