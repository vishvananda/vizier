//! Recipient-permitted reference topology for native semantic roots. This is one
//! graph component, not an executable state: complete object provenance, effects and
//! pending transactions must be supplied and validated by their owning components.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use super::semantic_costs::PaymentEvents;
use super::simulation_actions::Context;
use super::{SemanticCostSource, SemanticPaidCost, SemanticPaymentEvent, SimulationError};
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::state::{
    Color, LastKnownId, ManaKind, ManaRequirement, ModeId, ObjectReference, ObjectRole,
    RegionScope, RulesSource, StackChoices, TargetRef, TeamId, ZoneKind,
};
use crate::{
    AnalysisHandle, CommandOrigin, MagicEngine, MagicView, PendingVariable, Target,
    ViewerProjection,
};
use vizier_content_magic::{BasicLandType, CardDefId, TextWordDomain};
use vizier_core::{Hash256, ObjectId, PlayerId};

#[path = "semantic_hypothesis.rs"]
mod hypothesis;
#[path = "semantic_source_successors.rs"]
mod source_successors;
pub use hypothesis::{
    RecipientCardConstraints, RecipientHypothesisSource, hidden_zone_allocation_support,
    recipient_card_constraints, sample_root_hypothesis,
};
#[path = "semantic_voting_payoff.rs"]
mod voting_payoff;
pub use voting_payoff::{SemanticVotingPayoff, VotingPayoffStage};
#[path = "semantic_voting_choice.rs"]
mod voting_choice;
pub use voting_choice::{SemanticPendingVoting, SemanticVoteAnswer, SemanticVotingSubject};
#[path = "semantic_clash_choice.rs"]
mod clash_choice;
#[path = "semantic_public_library_piles.rs"]
mod public_library_piles;
pub use public_library_piles::SemanticPendingPublicLibraryPiles;
#[path = "semantic_cleanup_discard_choice.rs"]
mod cleanup_discard_choice;
pub use clash_choice::{SemanticClashCard, SemanticPendingClash};
#[path = "semantic_coin_flip_choice.rs"]
mod coin_flip_choice;
#[path = "semantic_component_choice.rs"]
mod component_choice;
#[path = "semantic_constrained_untap_choice.rs"]
mod constrained_untap_choice;
#[path = "semantic_damage_order_choice.rs"]
pub(super) mod damage_order_choice;
#[path = "semantic_discard_placement_choice.rs"]
mod discard_placement_choice;
#[path = "semantic_draw_replacement_choice.rs"]
mod draw_replacement_choice;
pub use cleanup_discard_choice::SemanticPendingCleanupDiscard;
pub use coin_flip_choice::SemanticPendingCoinFlip;
pub(in crate::game::analysis) use component_choice::component_definitions;
pub use component_choice::{SemanticComponentChoiceOrigin, SemanticPendingComponentChoice};
pub(in crate::game::analysis) use damage_order_choice::incoming_spell_damage;
pub use damage_order_choice::{
    SemanticCombatDamageChoice, SemanticDamageOrderOption, SemanticDamageOrderSubject,
    SemanticDamageShare, SemanticPendingDamageOrder,
};
pub use discard_placement_choice::{
    SemanticDiscardPlacementOrigin, SemanticPendingDiscardPlacement, SemanticPriorDiscardPlacement,
};
#[path = "semantic_discard_placement_prefix.rs"]
mod placement_prefix;
pub use draw_replacement_choice::{SemanticDrawReplacementAnswer, SemanticPendingDrawReplacement};
#[path = "semantic_death_replacement.rs"]
mod death_replacement_choice;
#[path = "semantic_destruction_protection.rs"]
mod destruction_protection_choice;
pub(in crate::game::analysis) use destruction_protection_choice::bind_option as bind_destruction_option;
pub(in crate::game::analysis) use destruction_protection_choice::export_answers as export_destruction_answers;
pub use destruction_protection_choice::{
    SemanticDestructionProtectionAnswer, SemanticDestructionProtectionOption,
    SemanticPendingDestructionProtection,
};
#[path = "semantic_life_gain_choice.rs"]
pub(super) mod life_gain_choice;
pub(in crate::game::analysis) use death_replacement_choice::bind_option as bind_death_option;
pub use death_replacement_choice::{
    SemanticDeathAnswer, SemanticDeathOption, SemanticPendingDeathReplacement,
};
pub(in crate::game) use life_gain_choice::MAXIMUM_LIFE_GAIN_ANSWERS;
pub use life_gain_choice::SemanticPendingLifeGainReplacement;
#[path = "semantic_legend_rule_choice.rs"]
mod legend_rule_choice;
pub use legend_rule_choice::SemanticPendingLegendRule;
#[path = "semantic_batch_optional_payments.rs"]
mod batch_optional_payments;
#[path = "semantic_draw_group_choice.rs"]
mod draw_group_choice;
#[path = "semantic_mana_ability_choice.rs"]
mod mana_ability_choice;
#[path = "semantic_mode_choice.rs"]
mod mode_choice;
#[path = "semantic_object_choice.rs"]
mod object_choice;
#[path = "semantic_object_group_choice.rs"]
mod object_group_choice;
#[path = "semantic_opening_bottom_choice.rs"]
mod opening_bottom_choice;
#[path = "semantic_outside_inventory.rs"]
mod outside_inventory;
#[path = "semantic_pending_cast.rs"]
mod pending_cast;
#[path = "semantic_pending_contract.rs"]
mod pending_contract;
pub use pending_contract::SemanticDecisionControl;
#[path = "semantic_combat_payment.rs"]
mod combat_declaration;
#[path = "semantic_pending_payment.rs"]
mod pending_payment;
pub use constrained_untap_choice::SemanticPendingConstrainedUntap;
pub use opening_bottom_choice::SemanticPendingOpeningBottom;
use pending_cast::{
    pending_announcement, pending_entry_values, pending_mana_ability, pending_resolution_subject,
    pending_subject, pending_targets, pending_variables,
};
#[path = "semantic_optional_untap_choice.rs"]
mod optional_untap_choice;
pub use optional_untap_choice::SemanticPendingOptionalUntap;
#[path = "semantic_reference_limits.rs"]
mod limits;
#[path = "semantic_priority.rs"]
mod priority;
use limits::validate_size;
#[path = "semantic_tap_state_choice.rs"]
mod tap_state_choice;
#[path = "semantic_text_word_choice.rs"]
mod text_word_choice;
#[path = "semantic_turn_replacement_choice.rs"]
mod turn_replacement_choice;
use dungeon::venture_choice;
pub use venture_choice::SemanticPendingVenture;
#[path = "semantic_perpetual_rows.rs"]
mod perpetual_rows;
pub use perpetual_rows::perpetual_row_admitted;
pub(in crate::game::analysis) use perpetual_rows::{concealed_records, layered_row_admitted};
#[path = "semantic_visible_private.rs"]
mod visible_private;
use visible_private::{
    revealed_draws, visible_library_cards, visible_other_hands, visible_recipient_hand,
};
#[path = "semantic_proliferate_choice.rs"]
mod proliferate_choice;
pub use proliferate_choice::SemanticPendingProliferate;
#[path = "semantic_caller_frames.rs"]
mod caller_frames;
pub use caller_frames::SemanticCallerFrame;
#[path = "semantic_value_choice.rs"]
mod value_choice;
pub use turn_replacement_choice::SemanticPendingTurnReplacement;
pub(in crate::game) use value_choice::resolution_progress;
pub use value_choice::{
    SemanticConcealedProgress, SemanticConcealedReference, SemanticCounterAdjustmentProgress,
    SemanticCounterChoiceProgress, SemanticPendingValueChoice, SemanticRecordedDamage,
    SemanticRecordedRecipient, SemanticRecordedTarget, SemanticRecordedValue,
    SemanticResolutionProgress, SemanticScalarPlayerIteration, SemanticScalarQueryObservation,
    SemanticTimeTravelProgress, SemanticValueChoiceSubject,
};
#[path = "semantic_trigger_order_choice.rs"]
mod trigger_order_choice;
pub use priority::SemanticPriorityState;
#[path = "semantic_object_reference_export.rs"]
mod object_reference_export;
#[path = "semantic_root.rs"]
mod root;
#[cfg(test)]
#[path = "semantic_root_audit_tests.rs"]
mod root_audit_tests;
#[path = "semantic_stack_resolving.rs"]
mod stack_resolving;
pub use root::{
    SemanticConcealedDiscardPlacement, SemanticConcealedGroupAnswer, SemanticHiddenCardSlot,
    SemanticHiddenRights, SemanticRootHypothesis,
};
#[path = "semantic_retained_construction.rs"]
mod retained_construction;
pub use retained_construction::{
    ObjectPlacement, reconstruct_ability_occurrence, reconstruct_object_placement,
    reconstruct_triggered_occurrence,
};
#[path = "semantic_combat.rs"]
mod combat;
pub use combat::{SemanticBandHandle, SemanticCombatHandle, SemanticCombatState};
#[path = "semantic_effect_construction.rs"]
mod effect_construction;
#[path = "semantic_evaluation_prefix.rs"]
mod evaluation_prefix;
pub use dungeon::{SemanticDungeonProgress, SemanticDungeonVisit};
pub use effect_construction::{SemanticEffectBinder, reconstruct_effects};
pub(in crate::game::analysis) use root::pending::venture::graph as dungeon;
#[path = "semantic_effects.rs"]
mod effects;
pub use effects::{SemanticEffectHandle, SemanticEffectKind, SemanticEffectState};

pub(super) use effects::effect_handles;
#[path = "semantic_players.rs"]
mod players;
#[path = "semantic_rules_history.rs"]
mod rules_history;
pub use players::{
    SemanticManaUnit, SemanticParticipation, SemanticPlayerState, SemanticTurnUsage,
};
pub use rules_history::{SemanticHistoryFact, reconstruct as reconstruct_rules_history};
#[path = "semantic_search.rs"]
mod search;
pub use search::{
    MAX_SEMANTIC_SEARCH_WORLDS, SemanticSearchRequest, semantic_belief_search,
    semantic_belief_search_evaluated, semantic_belief_search_with,
};
#[path = "semantic_search_worlds.rs"]
mod search_worlds;
pub use search_worlds::{set_adaptive_worlds, set_null_world};
#[path = "semantic_stored_relations.rs"]
mod stored_relations;
pub use stored_relations::SemanticRelation;
#[path = "semantic_turn.rs"]
mod turn;
pub use turn::SemanticTurnState;
#[path = "semantic_topology.rs"]
pub(super) mod topology;
pub use topology::SemanticTopology;
#[path = "semantic_zones.rs"]
mod zones;
pub use zones::{SemanticOpeningEmblem, SemanticZoneState};
#[path = "semantic_library_cast_sources.rs"]
mod library_cast_sources;
#[path = "semantic_library_land_permission.rs"]
mod library_land_permission;
pub use library_cast_sources::SemanticLibraryCastSource;

/// The one currently resolving stack incarnation; abilities have no card row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticResolvingReference {
    Object(SemanticObjectReference),
    Ability(SemanticAbilityHandle),
}

/// Snapshot identity is distinct from both current object identity and private
/// LKI allocation. A snapshot can refer to a source that is still alive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticSnapshotHandle(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SemanticObjectReference {
    Present(AnalysisHandle),
    Snapshot(SemanticSnapshotHandle),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticReferenceTarget {
    Object(SemanticObjectReference),
    /// An ability that left the stack. It has no record as an object, so the
    /// target stays only as an illegal one (rules 113.7a and 608.2b).
    DepartedAbility,
    Player(PlayerId),
    Team(TeamId),
}

/// Target group positions and target order are preserved alongside announcement
/// choices, paid costs and supported announcement metadata. Linked captures remain separate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticObjectReferences {
    pub source: Option<SemanticObjectReference>,
    /// A copy on the stack copied the announcement without casting a card.
    pub spell_is_copy: bool,
    pub sneak_defender: Option<(SemanticReferenceTarget, PlayerId)>,
    pub choices: Option<super::SemanticAnnouncementChoices>,
    pub paid_cost: Option<SemanticPaidCost>,
    /// Derived activated payload identity; absent for spells and triggered abilities.
    pub activated: Option<super::SemanticActivatedAnnouncement>,
    /// Ordinary triggered captures; linked and reflexive histories are separate.
    pub triggered: Option<super::SemanticTriggeredAnnouncement>,
    /// A rules-defined, source-less player ability; never a card definition.
    pub inherent: Option<SemanticInherentAnnouncement>,
    /// The initial interval of an ability's source-controlled duration.
    pub source_control_epoch: Option<super::SemanticTimestamp>,
    pub target_groups: Vec<Vec<SemanticReferenceTarget>>,
    /// Non-target selections. The announcer sees their own choices. During a
    /// staged spell, other recipients see the sacrificed permanent's public
    /// snapshot and see the selected library card only when the rule reveals
    /// it. Other selections remain private unless their rule gives a
    /// visibility proof; object visibility alone does not provide one.
    pub ordered: Vec<SemanticReferenceTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticInherentAnnouncement {
    pub controller: PlayerId,
    pub kind: crate::state::InherentAbilityKind,
    pub subject: Option<SemanticObjectReference>,
}

impl SemanticInherentAnnouncement {
    #[must_use]
    pub fn rules_text(&self) -> Vec<crate::VisibleRulesTextBlock> {
        crate::game::speed::visible_text(self.kind)
    }
}

impl SemanticObjectReferences {
    #[must_use]
    pub fn valid_source_control_shape(&self) -> bool {
        self.source_control_epoch.is_none()
            || (self.source.is_some() && (self.activated.is_some() ^ self.triggered.is_some()))
    }

    /// A source-less ability has no card announcement, cost or selections.
    #[must_use]
    pub fn valid_inherent_shape(&self) -> bool {
        self.inherent.is_none()
            || (self.source.is_none()
                && !self.spell_is_copy
                && self.choices.is_none()
                && self.paid_cost.is_none()
                && self.activated.is_none()
                && self.triggered.is_none()
                && self.target_groups.is_empty()
                && self.ordered.is_empty()
                && self.sneak_defender.is_none())
    }

    #[must_use]
    pub fn valid_spell_copy_shape(&self) -> bool {
        !self.spell_is_copy
            || (self.source.is_none()
                && self.choices.is_some()
                && self.paid_cost.is_some()
                && self.activated.is_none()
                && self.triggered.is_none()
                && self.inherent.is_none())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticStackReferences {
    pub object: AnalysisHandle,
    pub references: SemanticObjectReferences,
    /// A spell's card row; abilities have no card.
    pub spell: Option<SemanticObjectState<AnalysisHandle>>,
}

/// Shared permitted object fields for live battlefield rows and retained captures.
/// Historical rows are not inventory cards or links to a current successor.
/// Effective characteristics do not replace effect provenance or construction.
/// A face-down card unknown to the recipient has an opaque representation;
/// only a root hypothesis may assign its physical definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticObjectState<H = SemanticSnapshotHandle> {
    pub incarnation: super::SemanticIncarnation,
    pub location: super::SemanticLocation,
    pub characteristics: crate::state::CurrentCharacteristics,
    pub counters: crate::state::CounterBag,
    pub keyword_counter_stamps: crate::state::KeywordCounterStamps<super::SemanticTimestamp>,
    pub designations: Vec<super::SemanticDesignation>,
    pub permanent: Option<super::SemanticPermanentState>,
    pub relations: Vec<super::SemanticRelationSnapshot>,
    pub handle: H,
    pub representation: super::SemanticRowRepresentation,
    pub owner: PlayerId,
    pub references: SemanticObjectReferences,
    /// Public exile occurrence time for Foretell's later-turn permission.
    /// This is a graph-local ordering fact, never a native timestamp.
    pub foretold_at: Option<super::SemanticTimestamp>,
}

impl<H> SemanticObjectState<H> {
    /// The player from whose hand this object was cast, as its record of this
    /// kind states it.
    pub(super) fn recorded_hand(
        &self,
        engine: &MagicEngine,
        kind: crate::state::DesignationKindId,
        on_stack: bool,
    ) -> Option<PlayerId> {
        crate::game::cast_record::recorded_hand(
            engine.rules_query(),
            self.designations
                .iter()
                .filter(|record| record.kind == kind)
                .map(|record| &record.value),
            on_stack,
        )
    }

    /// The public designation may occur once on a permanent, including its
    /// last-known row. Copies and zone successors have their own records.
    #[must_use]
    pub fn harness_is_valid(&self) -> bool {
        let mut marks = self
            .designations
            .iter()
            .filter(|record| record.kind == crate::state::HARNESSED_DESIGNATION);
        marks.next().is_none_or(|record| {
            self.permanent.is_some()
                && record.slot == 0
                && record.value == crate::state::TypedValue::Bool(true)
                && record.duration == crate::state::Duration::Permanent
                && record.source
                    == SemanticCostSource::Rule(crate::game::permanent_designation::HARNESS_RULE)
                && marks.next().is_none()
        })
    }

    /// One public choice of two colors is an indivisible record. Independent
    /// choices of one color have their own provenance and may coincide.
    #[must_use]
    pub fn color_pair_is_valid(&self) -> bool {
        use crate::game::chosen_color_mana::PAIR_RULE;
        use crate::state::{CHOSEN_COLOR_DESIGNATION, Duration, TypedValue};
        let linked = SemanticCostSource::Rule(PAIR_RULE);
        let mut pair = self.designations.iter().filter(|row| row.source == linked);
        let Some(first) = pair.next() else {
            return true;
        };
        let Some(second) = pair.next() else {
            return false;
        };
        self.permanent.is_some()
            && pair.next().is_none()
            && first.kind == CHOSEN_COLOR_DESIGNATION
            && second.kind == CHOSEN_COLOR_DESIGNATION
            && first.id != second.id
            && first.created_at == second.created_at
            && first.duration == Duration::Permanent
            && second.duration == Duration::Permanent
            && first.slot == 0
            && second.slot == 1
            && matches!((&first.value, &second.value),
                (TypedValue::Color(a), TypedValue::Color(b)) if a != b)
            && !self
                .designations
                .iter()
                .any(|row| row.kind == CHOSEN_COLOR_DESIGNATION && row.source != linked)
    }

    /// The pair belongs to the object's entry declaration. Check the
    /// printed or copied abilities even if a later effect removed them.
    pub(super) fn validate_entry_colors(
        &self,
        pack: &crate::CardPack,
    ) -> Result<(), SimulationError> {
        if !self.color_pair_is_valid() {
            return Err(SimulationError::InvalidObservation);
        }
        let Some(choice) = self
            .designations
            .iter()
            .find(|row| row.kind == crate::state::CHOSEN_COLOR_DESIGNATION)
        else {
            return Ok(());
        };
        let paired =
            choice.source == SemanticCostSource::Rule(crate::game::chosen_color_mana::PAIR_RULE);
        if let Some(card) = self.representation.known()
            && let Some(face) = pack.catalog().face(card.face.face)
        {
            let abilities: &[_] = if let Some(copy) = &card.copy {
                &copy.copiable.abilities
            } else {
                &face.abilities
            };
            let declared = pack.entry_value_choices(abilities).iter().any(|choice| {
                matches!(choice, crate::cardpack::EntryValueChoice::ColorPair { .. })
            });
            if paired != declared {
                return Err(SimulationError::InvalidObservation);
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn foretell_timing_is_valid(&self) -> bool {
        crate::game::foretell::foretold(self.representation.face_down_rule())
            == self.foretold_at.is_some()
            && self.foretold_at.is_none_or(|time| time.0 != 0)
    }
}

pub type SemanticSnapshotIdentity = SemanticObjectState<SemanticSnapshotHandle>;

/// Identity of a resolved or departed ability occurrence. It can be an effect or
/// cost source, never an object that effects apply to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticAbilityHandle(pub u64);

/// A retained ability occurrence with the same permitted references as a stack
/// ability: source, announcement choices, paid cost and payload identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticAbilitySnapshot {
    pub handle: SemanticAbilityHandle,
    pub references: SemanticObjectReferences,
}

/// Recipient knowledge of a current public-name conjure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SemanticNamedConjureKnowledge {
    Visible(AnalysisHandle),
    Anonymous(std::num::NonZeroU32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticNamedConjuredCard {
    pub owner: PlayerId,
    pub definition: CardDefId,
    pub knowledge: SemanticNamedConjureKnowledge,
}

/// A card in the recipient's own visible hand. The exact card and its
/// projected identity are known to this recipient, unlike a sampled hand.
/// Rows are canonicalized by handle; their sequence is not hand order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticHandCard {
    pub handle: AnalysisHandle,
    pub definition: CardDefId,
    /// The perpetual record of the card, empty for a card without one.
    pub perpetual: Vec<super::SemanticDesignation>,
}

/// A decision that can be resumed from a recipient root without carrying an
/// authoritative cursor or its private fences. Other pending stages remain
/// explicitly unsupported by the root constructor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingModes {
    pub mana_ability: Option<SemanticSuspendedManaAbility>,
    pub suspended_payment: Option<Box<SemanticPendingPayment>>,
    pub collect_evidence: Option<(u16, Vec<AnalysisHandle>)>,
    /// The offered alternative cost already chosen for this cast.
    pub offered: Option<vizier_content_magic::AbilityDefId>,
    /// The caster already chose to pay the cost that a permission waives.
    pub waiver_declined: bool,
    pub gift: crate::state::GiftPromise,
    pub subject: SemanticPendingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub minimum: u32,
    pub maximum: u32,
    pub modes: Vec<ModeId>,
}

/// A previously made entry declaration permitted to this recipient. No object,
/// component, card or private cursor identity is permitted here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticEntryValue {
    Player(PlayerId),
    Color(Color),
    BasicLandType(BasicLandType),
    CreatureType(vizier_content_magic::SubtypeId),
    CardType(vizier_content_magic::CardTypeId),
    CardName(vizier_content_magic::CardNameId),
    /// Which way an entry offer was taken: one-based, among the chooser's
    /// own options. It names no card.
    Payment(u32),
}

/// A plain entry-declaration continuation with no prepared copy or retained
/// designation. A missing chosen value records a skipped opponent choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingEntryValues {
    pub effect_entry: bool,
    pub entry_integers: Vec<crate::state::GameInt>,
    /// Completed choices for earlier permanents in the current entry batch.
    pub prior_choices: Vec<Option<SemanticEntryValue>>,
    pub land_play: bool,
    pub land_face: Option<vizier_content_magic::FaceDefId>,
    /// The object that a played land copies, once chosen; that answer holds
    /// no value in `chosen`. For a spell, the object that its Aura copy
    /// copies while the entry asks what the copy enchants.
    pub land_copy: Option<AnalysisHandle>,
    pub spell: AnalysisHandle,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub chosen: Vec<Option<SemanticEntryValue>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticAssistManaWindows {
    pub assistant: Option<Vec<SemanticSelectedManaSource>>,
    pub caster: Option<Vec<SemanticSelectedManaSource>>,
}

/// A chooser-visible payment continuation. Its announcement is bound
/// through the same recipient handles as the public rows and hand card. Mana
/// already chosen during payment is retained as recipient-bound cursor history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingPayment {
    pub assist: Option<(
        PlayerId,
        PlayerId,
        Option<crate::SimulationPaymentSelection>,
    )>,
    pub assist_mana_windows: Option<SemanticAssistManaWindows>,
    /// The payment waits for one instruction of the resolving program.
    /// Reconstruct that instruction from the typed public program.
    pub instruction_payment: bool,
    /// One-based selected mode occurrence for a fixed target-controller counter tax.
    pub mode_position: Option<u32>,
    pub subject: SemanticPendingSubject,
    /// Only the paying recipient sees the proposed declaration before it commits.
    pub combat_declaration: Option<SemanticCombatDeclaration>,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub announcement: SemanticObjectReferences,
    /// Selections in decision order. Choosing a source does not yet tap it.
    pub selected_sources: Vec<SemanticSelectedManaSource>,
    /// Presence retains an explicit decline when a source has no accepted reward.
    pub selected_mana_rewards: SemanticPaymentTriggeredMana,
    /// Repeatable effect-mana selections, bound to graph-local effect identity.
    pub selected_special_sources: Vec<SemanticEffectHandle>,
    /// One mana per entry, indexed into the payer's ordered graph mana pool.
    pub selected_floating: Vec<u32>,
    /// Current legal offers, separate from the earlier staged selections.
    pub offered_sources: Vec<SemanticSelectedManaSource>,
    pub offered_special_sources: Vec<SemanticEffectManaOffer>,
    pub offered_sacrifices: Vec<AnalysisHandle>,
    /// Current counters of any kind that the payer can name, in offer order.
    pub offered_counters: Vec<SemanticCounterOffer>,
    /// Pool-unit indices that may contribute more mana to this payment.
    pub choosable_floating: Vec<u32>,
    pub cancelable: bool,
    /// Typed unpaid cost after the already staged payment selections.
    pub remaining: Vec<ManaRequirement>,
    /// Activation being paid, including its chosen output and optional triggers.
    pub mana_ability: Option<SemanticSuspendedManaAbility>,
    /// Remaining ordered cards for the production draw/pay-life-or-return owner.
    /// Only the chooser's current hand cards are carried; completed choices are not.
    pub drawn_card_life_queue: Vec<AnalysisHandle>,
}

/// One counter that the payer can name for a cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticCounterOffer {
    pub object: AnalysisHandle,
    pub kind: crate::state::CounterKindId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticEffectManaOffer {
    pub effect: SemanticEffectHandle,
    pub mana_kind: ManaKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticSuspendedManaAbility {
    pub activation: SemanticSelectedManaSource,
    /// `None` accepts all optional triggered mana; `Some` is the exact selection.
    pub triggered_mana: Option<Vec<SemanticTriggeredManaSelection>>,
    pub next_mana_trigger: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticTriggeredManaSelection {
    pub source: AnalysisHandle,
    pub ability: vizier_content_magic::AbilityDefId,
    pub amount: std::num::NonZeroU32,
    pub produced_kind: Option<ManaKind>,
}

pub type SemanticPaymentTriggeredMana =
    BTreeMap<AnalysisHandle, Vec<SemanticTriggeredManaSelection>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticPendingSubject {
    Cast(AnalysisHandle),
    CastBack(AnalysisHandle),
    CastFace {
        source: AnalysisHandle,
        face: vizier_content_magic::FaceDefId,
    },
    ResolutionSpell(AnalysisHandle),
    ResolutionAbility(AnalysisHandle),
    /// A card that returns from temporary exile and waits for its entry
    /// answers, bound in its exile zone.
    ReturnEntry(AnalysisHandle),
    /// The exact retired resolver, bound through the ability-snapshot namespace.
    RetainedResolutionAbility(SemanticAbilityHandle),
    /// An effect-owned payment permission, never an object or hidden ID.
    SpecialAction(SemanticEffectHandle),
    ActivatedAbility {
        source: AnalysisHandle,
        ability_ordinal: u32,
    },
    CombatDeclaration,
    /// An interrupted turn draw, authenticated by the first-draw history fact.
    TurnBoundary,
}

impl SemanticPendingSubject {
    /// Whether the resolving spell or ability can be at one of its modes
    /// (rule 700.2).
    #[must_use]
    pub const fn can_be_at_a_mode(self) -> bool {
        match self {
            Self::ResolutionSpell(_) | Self::ResolutionAbility(_) => true,
            Self::Cast(_)
            | Self::CastBack(_)
            | Self::CastFace { .. }
            | Self::ReturnEntry(_)
            | Self::RetainedResolutionAbility(_)
            | Self::SpecialAction(_)
            | Self::ActivatedAbility { .. }
            | Self::CombatDeclaration
            | Self::TurnBoundary => false,
        }
    }

    /// Whether the subject binds a live resolving spell's visible stack row.
    #[must_use]
    pub const fn is_resolving_spell(self) -> bool {
        match self {
            Self::ResolutionSpell(_) => true,
            Self::Cast(_)
            | Self::CastBack(_)
            | Self::CastFace { .. }
            | Self::ResolutionAbility(_)
            | Self::RetainedResolutionAbility(_)
            | Self::SpecialAction(_)
            | Self::ActivatedAbility { .. }
            | Self::CombatDeclaration
            | Self::ReturnEntry(_)
            | Self::TurnBoundary => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticCombatDeclaration {
    Attack {
        attacker_defenders: Vec<(AnalysisHandle, crate::SimulationTarget)>,
        attackers: Vec<AnalysisHandle>,
        defender: PlayerId,
        bands: Vec<Vec<AnalysisHandle>>,
    },
    Block {
        blocks: Vec<(AnalysisHandle, AnalysisHandle)>,
    },
}

/// A chooser-visible variable declaration before targets or payment. The
/// subject may still be in hand during casting, so opponents receive only the
/// opaque pending marker until a private-safe continuation is available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingVariables {
    pub entry_values: Vec<Option<SemanticEntryValue>>,
    pub subject: SemanticPendingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub variables: Vec<PendingVariable>,
    pub announcement: SemanticObjectReferences,
    pub mana_ability: Option<SemanticSuspendedManaAbility>,
    /// Proved public entry-exile selections awaiting their counter assignments.
    pub prior: Vec<SemanticPriorObjectGroup>,
    /// An evaluated public effect is paused before introducing a permanent.
    pub effect_entry: bool,
    /// Earlier as-enters integer answers, in production entry order.
    pub entry_integers: Vec<crate::state::GameInt>,
}

/// Chooser-visible target selection. Candidate objects use current
/// recipient handles, never authoritative object IDs or hidden successor IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingTargets {
    /// Already ordered triggers waiting for this target announcement to finish.
    pub ordered_triggers: Vec<SemanticQueuedTrigger>,
    pub entry_values: Vec<Option<SemanticEntryValue>>,
    /// Earlier entry answers, used to reconstruct the public evaluated instruction.
    pub entry_integers: Vec<crate::state::GameInt>,
    /// Earlier answers that gave an entrant its host or what it attacks, in
    /// the order of the questions.
    pub entry_defenders: Vec<SemanticReferenceTarget>,
    pub subject: SemanticPendingSubject,
    pub purpose: SemanticTargetChoicePurpose,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub groups: Vec<SemanticPendingTargetGroup>,
    pub announcement: SemanticObjectReferences,
}

/// The rule resumed by the target-shaped command. Player selections are not
/// targets of that rule and must retain their independently validated purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticTargetChoicePurpose {
    CounterDistribution,
    /// The player or planeswalker that an entering creature attacks.
    EntryDefender,
    /// What an Aura that enters without being cast will enchant (CR 303.4f).
    EntryHost,
    EntryAura {
        aura: AnalysisHandle,
        mode_position: Option<u32>,
    },
    Targets,
    Gift,
    TargetChooser,
    ResolutionOpponent,
    ResolutionNumber,
    /// Which opponent chooses the mode of the spell being cast.
    ModeChooser,
    /// Which opponent a cost of the spell gives life.
    CostRecipient,
}

impl SemanticTargetChoicePurpose {
    /// Whether an entering permanent asks. Only such a choice carries the
    /// earlier entry answers.
    #[must_use]
    pub const fn asks_entry_question(self) -> bool {
        match self {
            Self::EntryDefender | Self::EntryHost => true,
            Self::CounterDistribution
            | Self::EntryAura { .. }
            | Self::Targets
            | Self::Gift
            | Self::TargetChooser
            | Self::ResolutionOpponent
            | Self::ResolutionNumber
            | Self::ModeChooser
            | Self::CostRecipient => false,
        }
    }
}

/// A chooser-visible resolution selection. Candidate and already selected
/// objects use recipient handles; the selection order is rules-bearing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingObjectChoice {
    pub subject: SemanticPendingSubject,
    pub origin: SemanticObjectChoiceOrigin,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub candidates: Vec<AnalysisHandle>,
    pub chosen: Vec<AnalysisHandle>,
    /// Presentation choice handles for departed source incarnations. Each
    /// binds to a permitted snapshot, never to a current physical successor.
    pub retained_candidates: BTreeMap<AnalysisHandle, SemanticSnapshotHandle>,
    /// Chooser-visible cards in a private library. Positions appear only in
    /// `ordered_inspection` when the current choice discloses them.
    pub inspected: Vec<SemanticInspectedCard>,
    /// A pending top-library look's inspected handles from top to bottom.
    /// Empty for unordered searches and non-library choices.
    pub ordered_inspection: Vec<AnalysisHandle>,
    /// These cards were explicitly looked at before choosing how to arrange them.
    pub explicit_look: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticObjectChoiceOrigin {
    EvaluatedEntryCopy,
    EvaluatedCloakSubset {
        mode_position: Option<u32>,
    },
    Direct,
    EvaluatedBlight,
    EvaluatedDrawCast,
    EvaluatedSource,
    /// Public remaining repetitions of the pinned populate operation.
    EvaluatedPopulate {
        remaining: i64,
    },
    EvaluatedDiscard,
    /// The random card has already been publicly revealed. `chosen` binds
    /// that card; the sole candidate is the current resolving stack subject.
    EvaluatedRandomHandLife,
    /// Index in the pinned program's ordered public connive occurrences.
    /// It identifies the current discard after its draw, not a VM cursor.
    EvaluatedConnive {
        occurrence: u32,
    },
}

/// A chooser-visible multi-object selection with its proved production subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingObjectGroup {
    /// A resolving ability's exact cost must be paid when its group is offered.
    pub mandatory_payment: bool,
    /// Choosing no objects accepts damage. Declining is a separate response.
    pub optional_sacrifice_or_damage: bool,
    /// One-based position among the selected modes, including repetitions.
    pub mode_position: Option<u32>,
    /// Public bounded phase in a typed discard/sacrifice instruction sequence.
    pub resource_payment: Option<u16>,
    pub subject: SemanticPendingSubject,
    /// Only an unpaid attack land-sacrifice group carries a combat declaration.
    pub combat_declaration: Option<SemanticCombatDeclaration>,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub source: Option<AnalysisHandle>,
    pub kind: crate::ObjectGroupChoiceKind,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub candidates: Vec<AnalysisHandle>,
    /// Cards temporarily visible while the chooser searches a private library.
    pub inspected: Vec<SemanticInspectedCard>,
    /// Earlier answers retained by the resolving spell, in decision order.
    pub prior: Vec<SemanticPriorObjectGroup>,
    pub prior_placements: Vec<SemanticPriorDiscardPlacement>,
    /// The completed APNAP prefix when later state changed eligibility.
    pub completed_sacrifice_slots: Vec<SemanticCompletedSacrificeSlot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticCompletedSacrificeSlot {
    pub player: PlayerId,
    pub role: u8,
    pub selected: Option<SemanticObjectReference>,
    pub newly_eligible: Vec<SemanticSnapshotHandle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPriorObjectGroup {
    /// The rule's answering subject, independently of card ownership and authority.
    pub decision_player: PlayerId,
    pub source: Option<AnalysisHandle>,
    pub kind: crate::ObjectGroupChoiceKind,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub candidates: Vec<AnalysisHandle>,
    pub selected: Vec<AnalysisHandle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticInspectedCard {
    pub handle: AnalysisHandle,
    pub definition: CardDefId,
    pub owner: PlayerId,
    /// Position from the top when a private knowledge grant names it.
    pub depth: Option<u32>,
    /// The perpetual record of the card, empty for a card without one.
    pub perpetual: Vec<super::SemanticDesignation>,
}

/// A card currently visible in another player's hand. Concealed neighbors
/// have no row or handle in this recipient graph. Rows use owner/handle order,
/// not hand order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticVisibleHandCard {
    pub handle: AnalysisHandle,
    pub definition: CardDefId,
    pub owner: PlayerId,
    /// The perpetual record of the card, empty for a card without one.
    pub perpetual: Vec<super::SemanticDesignation>,
}

/// One recipient-visible library card. Depth is measured from the current
/// top; unrevealed neighbors stay hidden. The graph field distinguishes a
/// durable positioned card from a temporary open-draw reveal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticRevealedDrawCard {
    pub handle: AnalysisHandle,
    pub definition: CardDefId,
    pub owner: PlayerId,
    pub depth: u32,
    /// The perpetual record of the card, empty for a card without one.
    pub perpetual: Vec<super::SemanticDesignation>,
}

/// A chooser-visible text replacement on a bound spell or permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticPendingTextWord {
    pub subject: SemanticPendingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub target: AnalysisHandle,
    pub domain: TextWordDomain,
}

/// A resolving spell or ability's chooser-visible tap/untap target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticPendingTapState {
    pub subject: SemanticPendingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub target: AnalysisHandle,
}

/// A resolving spell's forced mana-source choice, with ordered prior taps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingManaAbilityChoice {
    pub subject: SemanticPendingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub lands: Vec<AnalysisHandle>,
    pub selected_sources: Vec<SemanticSelectedManaSource>,
    /// Ordered activations currently offered after the earlier selections.
    pub candidates: Vec<SemanticSelectedManaSource>,
}

/// A queued, recipient-visible trigger. Its original event and trigger IDs
/// are private allocator details; queue order is the only identity here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticQueuedTrigger {
    Card {
        source: SemanticObjectReference,
        announcement: super::SemanticTriggeredAnnouncement,
    },
    Inherent(SemanticInherentAnnouncement),
}

impl SemanticQueuedTrigger {
    #[must_use]
    pub const fn controller(&self) -> PlayerId {
        match self {
            Self::Card { announcement, .. } => announcement.controller,
            Self::Inherent(announcement) => announcement.controller,
        }
    }
}

/// The complete ready queue at a chooser-visible trigger-order decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingTriggerOrder {
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub queued: Vec<SemanticQueuedTrigger>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingTargetGroup {
    pub id: u32,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub allow_repeated: bool,
    pub legal_targets: Vec<SemanticReferenceTarget>,
    pub candidate_partitions: Vec<Vec<SemanticReferenceTarget>>,
    /// What the chosen targets must hold together.
    pub relations: Vec<crate::game::TargetGroupRelation<SemanticReferenceTarget>>,
    pub division_total: Option<i64>,
    /// The shares may add up to less than `division_total`.
    pub division_at_most: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticSelectedManaSource {
    pub source: AnalysisHandle,
    pub ability_ordinal: u32,
    pub mana_kind: Option<crate::state::ManaPick>,
    pub counters_removed: Option<u32>,
    pub sacrifice: Option<AnalysisHandle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticReferenceGraph {
    /// Physical commander designations on currently recipient-bound objects.
    pub commanders: Vec<super::SemanticCommanderComponent>,
    /// The lit numbers of the Attraction cards in public places.
    pub attraction_lights: Vec<super::SemanticAttractionLights>,
    /// Prior casts or damage are tied to a physical card without a recipient binding.
    pub commander_history_incomplete: bool,
    pub topology: SemanticTopology,
    pub cardpack_hash: Hash256,
    pub viewer: PlayerId,
    /// Bounded, publicly disclosed setup copies. A handle is present only
    /// while that physical copy is independently visible to this recipient.
    pub scenario_cards: Vec<SemanticScenarioCard>,
    pub stack: Vec<SemanticStackReferences>,
    /// Public stack-resolution identity, live or retained after a zone change.
    pub resolving: Option<SemanticResolvingReference>,
    pub resolving_since: Option<super::SemanticTimestamp>,
    pub resolving_draw_floor: Option<u32>,
    /// Targets of the resolving object that were illegal at its start.
    pub resolving_illegal_slots: Vec<u32>,
    pub battlefield: Vec<SemanticObjectState<AnalysisHandle>>,
    pub recipient_hand: Vec<SemanticHandCard>,
    /// Conjured inventory from public fixed-name creation, projected without
    /// a location when its current object is concealed.
    pub named_conjured_cards: Vec<SemanticNamedConjuredCard>,
    /// This active game's remaining outside-game definitions owned by the
    /// recipient. Other players' inventories remain public counts; a choice
    /// may additionally reach enclosing-game cards.
    pub recipient_outside_game: Vec<CardDefId>,
    pub visible_other_hands: Vec<SemanticVisibleHandCard>,
    pub combat: Option<SemanticCombatState>,
    pub turn: SemanticTurnState,
    /// Public designation of the active game, even with no bound permanent.
    pub day_night: crate::state::DayNight,
    pub priority: SemanticPriorityState,
    /// A decision or paused transaction is in progress. Only stages with a
    /// matching typed continuation can currently build a root.
    pub pending: bool,
    pub decision_control: Option<SemanticDecisionControl>,
    pub pending_modes: Option<SemanticPendingModes>,
    pub pending_entry_values: Option<SemanticPendingEntryValues>,
    pub pending_payment: Option<SemanticPendingPayment>,
    pub pending_variables: Option<SemanticPendingVariables>,
    pub pending_targets: Option<SemanticPendingTargets>,
    pub pending_object_choice: Option<SemanticPendingObjectChoice>,
    /// Prior public copy selections or declines for an uncommitted token entry.
    pub effect_copy_entry: Option<Vec<Option<AnalysisHandle>>>,
    /// The cards that the resolution chose to put onto the battlefield, while a
    /// question of one of them waits. Only the decision authority has them.
    pub entry_selection: Option<Vec<AnalysisHandle>>,
    pub pending_object_group: Option<SemanticPendingObjectGroup>,
    pub pending_clash: Option<SemanticPendingClash>,
    pub pending_public_library_piles: Option<SemanticPendingPublicLibraryPiles>,
    /// A public ascending auction paired with the current numeric decision.
    pub bidding: Option<Box<crate::state::BiddingInstruction>>,
    /// Public quantity decisions and progress belonging to the resolving instruction.
    pub bounded_draw_progress: Option<crate::state::BoundedDrawProgress>,
    /// Where a resolution with several choices waits.
    pub resolution_progress: Option<SemanticResolutionProgress>,
    /// The resolutions that wait while an event body runs inside them.
    pub caller_frames: Vec<SemanticCallerFrame>,
    pub pending_voting: Option<SemanticPendingVoting>,
    pub voting_payoff: Option<SemanticVotingPayoff>,
    pub pending_text_word: Option<SemanticPendingTextWord>,
    pub pending_tap_state: Option<SemanticPendingTapState>,
    pub pending_mana_ability_choice: Option<SemanticPendingManaAbilityChoice>,
    pub pending_trigger_order: Option<SemanticPendingTriggerOrder>,
    pub pending_optional_untap: Option<SemanticPendingOptionalUntap>,
    pub pending_constrained_untap: Option<SemanticPendingConstrainedUntap>,
    pub pending_turn_replacement: Option<SemanticPendingTurnReplacement>,
    pub pending_opening_bottom: Option<SemanticPendingOpeningBottom>,
    pub pending_coin_flip: Option<SemanticPendingCoinFlip>,
    pub pending_component_choice: Option<SemanticPendingComponentChoice>,
    pub pending_damage_order: Option<SemanticPendingDamageOrder>,
    pub pending_draw_replacement: Option<SemanticPendingDrawReplacement>,
    pub pending_life_gain_replacement: Option<SemanticPendingLifeGainReplacement>,
    pub pending_death_replacement: Option<SemanticPendingDeathReplacement>,
    pub pending_destruction_protection: Option<SemanticPendingDestructionProtection>,
    pub pending_batch_optional_payment_answers:
        Vec<crate::BatchOptionalPaymentAnswer<AnalysisHandle>>,
    /// A temporary public reveal, including on a nonacting recipient's view.
    pub revealed_draw: Option<SemanticRevealedDrawCard>,
    /// Earlier cards revealed by the same still-open draw request. They remain
    /// at their original library depths until the request commits.
    pub prior_revealed_draws: Vec<SemanticRevealedDrawCard>,
    /// Cards visible at a currently known library position, excluding any
    /// already bound by a pending inspection or open-draw reveal.
    pub visible_library: Vec<SemanticRevealedDrawCard>,
    /// An issued current-top cast source without a disclosed card definition.
    pub library_cast_sources: Vec<SemanticLibraryCastSource>,
    pub draw_cast_source: Option<super::SemanticDrawCastSource>,
    /// Libraries whose current top this recipient may see, through a private
    /// look or a public reveal. These rights are not durable object grants.
    pub library_top_look: Vec<PlayerId>,
    pub pending_cleanup_discard: Option<SemanticPendingCleanupDiscard>,
    pub pending_legend_rule: Option<SemanticPendingLegendRule>,
    pub pending_value_choice: Option<SemanticPendingValueChoice>,
    pub pending_venture: Option<SemanticPendingVenture>,
    pub pending_proliferate: Option<SemanticPendingProliferate>,
    pub pending_discard_placement: Option<SemanticPendingDiscardPlacement>,
    /// Every participant in the active game, in player order.
    pub players: Vec<SemanticPlayerState>,
    /// Public zones other than the battlefield and stack, in region order.
    pub zones: Vec<SemanticZoneState>,
    /// Stored relations such as attachments, in creation order.
    pub relations: Vec<SemanticRelation>,
    /// Active-game effects of every family in creation order.
    pub effects: Vec<SemanticEffectState>,
    /// What the rules read of the game's past, as this recipient knows it.
    pub rules_history: Vec<SemanticHistoryFact>,
    pub snapshots: Vec<SemanticSnapshotIdentity>,
    pub ability_snapshots: Vec<SemanticAbilitySnapshot>,
    /// Shared payment, damage and combat-event order, without private gaps.
    pub event_order: Vec<SemanticPaymentEvent>,
    pub history: super::SemanticHistory,
    pub locations: super::SemanticLocations,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticScenarioCard {
    pub slot: u32,
    pub owner: PlayerId,
    pub definition: CardDefId,
    pub handle: Option<AnalysisHandle>,
}

// Keep the portable semantic boundary visible to the compatibility inventory.
const RECIPIENT_GRAPH_SCHEMA_VERSION: u32 = 242;

impl SemanticReferenceGraph {
    /// Verify named virtual inventory and existing private-row bindings.
    ///
    /// # Errors
    /// Rejects unsupported definitions, hidden handles or conflicting inventory.
    pub fn validate_named_conjure(&self, pack: &crate::CardPack) -> Result<(), SimulationError> {
        super::semantic_named_conjure::validate(pack, self, &self.named_conjured_cards)
    }

    /// An exile-linked source's restriction and the disclosed original card.
    /// The outer option distinguishes this from other mana restrictions.
    #[must_use]
    pub fn linked_mana_spell(
        &self,
        source: SemanticObjectReference,
    ) -> Option<Option<SemanticObjectReference>> {
        use crate::state::{EffectKind, RuleQueryKind, TypedValue};
        let note = self
            .effects
            .iter()
            .filter(|effect| {
                effect.source == SemanticCostSource::Object(source)
                    && matches!(&effect.kind, EffectKind::Query(query)
                    if query.kind == RuleQueryKind::Permission
                        && query.query == crate::game::linked_exile_mana::PAYMENT_NOTE)
            })
            .max_by_key(|effect| effect.created_at.0)?;
        match note.captured.as_slice() {
            [TypedValue::Bool(true), TypedValue::Object(card), ..] => Some(Some(*card)),
            [TypedValue::Bool(false), ..] => Some(None),
            _ => None,
        }
    }

    pub const SCHEMA_VERSION: u32 = RECIPIENT_GRAPH_SCHEMA_VERSION;

    /// Whether the current view contains a face-down card whose definition
    /// the recipient cannot supply to a concrete cost root.
    #[must_use]
    pub fn has_opaque_row(&self) -> bool {
        self.battlefield
            .iter()
            .chain(self.zones.iter().flat_map(|zone| &zone.cards))
            .chain(self.stack.iter().filter_map(|entry| entry.spell.as_ref()))
            .any(|row| row.representation.is_face_down())
    }

    /// Whether this recipient graph's active match enables the shared ante
    /// zone. Candidate starting decks use this public scenario fact.
    #[must_use]
    pub fn ante_enabled(&self) -> bool {
        self.locations.regions.iter().any(|region| {
            region.configuration.kind == ZoneKind::Ante
                && region.configuration.scope == RegionScope::Shared
        })
    }
}

impl MagicEngine {
    /// Export source/selected-target closure through production visibility.
    /// Snapshot handles are assigned by permitted stack/group traversal. No hidden
    /// successor, component, raw event number, allocator or live cursor enters the result.
    /// This native component neither widens V8 admission nor supplies a full root.
    ///
    /// # Errors
    /// Rejects missing visibility, unsupported visible identities and excessive
    /// graph size. A missing required edge is never silently omitted.
    pub fn semantic_reference_graph(
        &self,
        viewer: PlayerId,
    ) -> Result<SemanticReferenceGraph, SimulationError> {
        if self.rules_query().player(viewer).is_none() {
            return Err(SimulationError::InvalidAction);
        }
        if self
            .cost_query_regions
            .as_ref()
            .is_some_and(|domain| domain.has_compacted_library_positions())
        {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let (context, _) = Context::semantic_seed(self, &BTreeMap::new(), viewer)?;
        export(self, &context)
    }
}

#[path = "semantic_reference_export.rs"]
mod reference_export;
pub(super) use reference_export::export;
#[cfg(any(debug_assertions, feature = "performance-harness"))]
#[path = "semantic_audit_successors.rs"]
mod audit_successors;
#[cfg(any(debug_assertions, feature = "performance-harness"))]
pub(super) use audit_successors::audit_successors;
pub(in crate::game) use reference_export::projected_graph;
struct Closure<'a> {
    engine: &'a MagicEngine,
    context: &'a Context,
    past: BTreeMap<LastKnownId, SemanticSnapshotHandle>,
    pending: Vec<LastKnownId>,
    abilities: BTreeMap<LastKnownId, SemanticAbilityHandle>,
    pending_abilities: Vec<LastKnownId>,
}

#[derive(Clone, Copy)]
struct RecipientRowVisibility {
    owner: PlayerId,
    definition_visible: bool,
}

struct Namespaces {
    history: super::semantic_history::History,
    events: PaymentEvents,
    locations: super::semantic_locations::Locations,
}

impl Closure<'_> {
    /// A stack spell's card row, through the same visibility as the
    /// battlefield. An unknown face-down spell has an opaque row.
    fn stack_spell(
        &mut self,
        handle: AnalysisHandle,
        namespaces: &mut Namespaces,
    ) -> Result<Option<SemanticObjectState<AnalysisHandle>>, SimulationError> {
        let engine = self.engine;
        let id = self.context.object(handle)?;
        let query = engine.rules_query();
        let object = query
            .object(id)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        if !matches!(object.role, ObjectRole::Spell(_)) {
            return Ok(None);
        }
        let visible = self
            .context
            .view
            .stack
            .iter()
            .find(|visible| self.context.handle(visible.handle).ok() == Some(handle))
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let definition_visible = visible.definition.is_some();
        let characteristics = if object
            .representation
            .card_like()
            .is_some_and(|card| card.face.face_down.is_some())
        {
            if !visible.face_down
                || (definition_visible && visible.definition != engine.card_definition(id))
            {
                return Err(SimulationError::IncompleteKnowledge);
            }
            query
                .current_characteristics(id)
                .map_err(|_| SimulationError::IncompleteKnowledge)?
        } else {
            let mut projection = ViewerProjection::new(self.context.view.viewer, 1);
            engine
                .stack_ability_source(
                    self.context.view.viewer,
                    &ObjectReference::Live(id),
                    &mut projection,
                )
                .ok_or(SimulationError::IncompleteKnowledge)?
                .characteristics
                .into_owned()
        };
        let owner = query
            .reference_owner(&ObjectReference::Live(id))
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let relations = super::semantic_relations::live(engine, id)?;
        self.object_state(
            object,
            &characteristics,
            RecipientRowVisibility {
                owner,
                definition_visible,
            },
            (
                handle,
                super::SemanticIncarnation::Present(handle),
                SemanticObjectReference::Present(handle),
            ),
            &relations,
            namespaces,
        )
        .map(Some)
    }

    fn battlefield(
        &mut self,
        namespaces: &mut Namespaces,
    ) -> Result<Vec<SemanticObjectState<AnalysisHandle>>, SimulationError> {
        if self.context.view.battlefield.len() > super::MAX_COMBAT_ANALYSIS_PERMANENTS {
            return Err(SimulationError::WorkBudget);
        }
        let engine = self.engine;
        self.context
            .view
            .battlefield
            .iter()
            .map(|visible| {
                let handle = self.context.handle(visible.handle)?;
                let id = self.context.object(handle)?;
                let query = engine.rules_query();
                let object = query
                    .object(id)
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                let region = query
                    .active_game()
                    .regions
                    .get(object.location.region)
                    .ok_or(SimulationError::InvalidObservation)?;
                // Definition visibility alone does not authorize private-zone metadata.
                if region.kind != crate::state::ZoneKind::Battlefield
                    || region.visibility != crate::state::VisibilityPolicy::Public
                    || object.location.container.is_some()
                    || !matches!(object.role, ObjectRole::Permanent(_))
                {
                    return Err(SimulationError::IncompleteKnowledge);
                }
                let definition_visible = match visible.definition {
                    crate::VisiblePermanentDefinition::FaceDown => false,
                    crate::VisiblePermanentDefinition::Card(_)
                    | crate::VisiblePermanentDefinition::Token(_) => true,
                };
                let characteristics = if object
                    .representation
                    .card_like()
                    .is_some_and(|card| card.face.face_down.is_some())
                {
                    let card = object
                        .representation
                        .card_like()
                        .ok_or(SimulationError::IncompleteKnowledge)?;
                    if !visible.face_down
                        || !super::semantic_representation::face_down_definition(
                            visible.definition,
                            &card.substrate,
                        )
                    {
                        return Err(SimulationError::IncompleteKnowledge);
                    }
                    query
                        .current_characteristics(id)
                        .map_err(|_| SimulationError::IncompleteKnowledge)?
                } else {
                    let mut projection = ViewerProjection::new(self.context.view.viewer, 1);
                    engine
                        .stack_ability_source(
                            self.context.view.viewer,
                            &ObjectReference::Live(id),
                            &mut projection,
                        )
                        .ok_or(SimulationError::IncompleteKnowledge)?
                        .characteristics
                        .into_owned()
                };
                let owner = query
                    .reference_owner(&ObjectReference::Live(id))
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                let relations = super::semantic_relations::live(engine, id)?;
                self.object_state(
                    object,
                    &characteristics,
                    RecipientRowVisibility {
                        owner,
                        definition_visible,
                    },
                    (
                        handle,
                        super::SemanticIncarnation::Present(handle),
                        SemanticObjectReference::Present(handle),
                    ),
                    &relations,
                    namespaces,
                )
            })
            .collect()
    }

    fn object_state<H>(
        &mut self,
        object: &crate::state::ObjectState,
        characteristics: &crate::state::CurrentCharacteristics,
        visibility: RecipientRowVisibility,
        identity: (H, super::SemanticIncarnation, SemanticObjectReference),
        relations: &[crate::state::RelationSnapshot],
        namespaces: &mut Namespaces,
    ) -> Result<SemanticObjectState<H>, SimulationError> {
        let region = self
            .engine
            .rules_query()
            .active_game()
            .regions
            .get(object.location.region)
            .ok_or(SimulationError::InvalidObservation)?;
        if !crate::state::role_matches_zone(&object.role, region.kind) {
            return Err(SimulationError::InvalidObservation);
        }
        let location = namespaces.locations.bind(self.engine, &object.location)?;
        let card = object
            .representation
            .card_like()
            .ok_or(SimulationError::IncompleteKnowledge)?;
        if card.face.face_down
            == Some(crate::game::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS)
            && matches!(region.kind, ZoneKind::Battlefield | ZoneKind::Stack)
            && self.engine.pack.tracks_player_acts()
        {
            let query = self.engine.rules_query();
            let actor = crate::game::cast_record::recorded_hand(
                query,
                object
                    .designations
                    .iter()
                    .filter(|record| record.kind == crate::state::CAST_ORIGIN_DESIGNATION)
                    .map(|record| &record.value),
                region.kind == ZoneKind::Stack,
            )
            .ok_or(SimulationError::InvalidObservation)?;
            let cast = crate::game::cast_record::object_origin(query, object)
                .flatten()
                .ok_or(SimulationError::InvalidObservation)?;
            if cast.zone != vizier_rules::CastZone::Hand || cast.owner != Some(actor) {
                return Err(SimulationError::InvalidObservation);
            }
        }
        let representation = if card.face.face_down.is_some() && !visibility.definition_visible {
            super::SemanticRowRepresentation::OpaqueFaceDown(
                super::semantic_representation::export_opaque(self.engine, card)?,
            )
        } else {
            super::SemanticRowRepresentation::Known(super::semantic_representation::export(
                self.engine,
                card,
                visibility.definition_visible,
                &mut namespaces.history,
                &mut namespaces.events,
                |reference| {
                    // A copy keeps the values of a card that went back into a
                    // library (rule 707.2b). Naming the card would tell its
                    // place, so the layer names the copying object instead.
                    if self.is_hidden_copy_source(card, reference) {
                        return Ok(identity.2);
                    }
                    self.reference(reference)
                },
            )?)
        };
        let mut row = SemanticObjectState {
            handle: identity.0,
            incarnation: identity.1,
            location,
            representation,
            owner: visibility.owner,
            characteristics: super::semantic_snapshot_characteristics::export(
                self.engine,
                characteristics,
            )?,
            permanent: self.permanent(
                &object.role,
                &mut namespaces.history,
                &mut namespaces.events,
            )?,
            relations: super::semantic_relations::map(
                self.engine,
                object.id,
                identity.2,
                relations,
                |reference| self.reference(reference),
            )?,
            counters: super::semantic_counters::export(&object.counters)?,
            keyword_counter_stamps: crate::state::keyword_counter_stamps::map(
                object.keyword_counter_stamps.as_deref(),
                |stamp| namespaces.history.timestamp(*stamp),
            )?,
            // Rule 702.106a: the chosen name of a hidden agenda is secret, so
            // a row that does not show the card states no choice of it.
            designations: self.designations(
                if crate::state::agenda::is_hidden(object) && !visibility.definition_visible {
                    &[]
                } else {
                    &object.designations
                },
                &mut namespaces.history,
            )?,
            references: self.references(object, namespaces)?,
            foretold_at: if crate::game::foretell::foretold(card.face.face_down) {
                if region.kind != crate::state::ZoneKind::Exile {
                    return Err(SimulationError::InvalidObservation);
                }
                Some(namespaces.history.timestamp(object.created_at)?)
            } else {
                None
            },
        };
        if region.kind == ZoneKind::Stack {
            state_hand_cast(self.engine, object, &mut row.designations);
        }
        row.validate_entry_colors(&self.engine.pack)?;
        Ok(row)
    }

    /// Whether a copy layer of `card` names a card of a library that the
    /// viewer cannot see.
    fn is_hidden_copy_source(
        &self,
        card: &crate::state::CardLikeRepresentation,
        reference: &ObjectReference,
    ) -> bool {
        let ObjectReference::Live(source) = reference else {
            return false;
        };
        card.copy.as_ref().is_some_and(|top| {
            std::iter::once(&**top)
                .chain(&top.beneath)
                .any(|layer| layer.copied_from == *reference)
        }) && self.context.bound_object(*source).is_err()
            && self
                .engine
                .rules_query()
                .object(*source)
                .is_some_and(|state| {
                    self.engine
                        .rules_query()
                        .active_game()
                        .regions
                        .get(state.location.region)
                        .is_some_and(|region| region.kind == ZoneKind::Library)
                })
    }

    fn designations(
        &mut self,
        values: &[crate::state::DesignationState],
        history: &mut super::semantic_history::History,
    ) -> Result<Vec<super::SemanticDesignation>, SimulationError> {
        // A snapshot's record can name a card that has left exile since. That
        // entry states nothing now, so neither the graph nor its rebuild has it.
        // A source of spent mana that left since is read as it last was.
        let values = values
            .iter()
            .filter(|entry| !crate::state::exile_record::ended(&self.engine.state, entry))
            // A chosen object that left is nothing to the abilities that name
            // it, so the graph states the choice only while the object lasts.
            .filter(|entry| {
                entry.kind != crate::state::CHOSEN_OBJECT_DESIGNATION
                    || matches!(
                        &entry.value,
                        crate::state::TypedValue::Object(crate::state::ObjectReference::Live(object))
                            if self.engine.state.objects().get(*object).is_some()
                    )
            })
            .map(|entry| {
                let mut entry = entry.clone();
                // So is the permanent that an attacker was declared to
                // attack, and the source of a mark: a snapshot keeps the
                // reference that the object held, also after that one left
                // (rules 506.4c and 608.2h).
                if let crate::state::RulesSource::Object(source) = &entry.source
                    && let Some(source) = self.engine.rules_query().as_it_last_was(source)
                {
                    entry.source = crate::state::RulesSource::Object(source.into_owned());
                }
                if (entry.kind == crate::game::casting_mana::MARKER
                    || entry.kind == crate::state::DECLARED_DEFENDER)
                    && let crate::state::TypedValue::Object(source) = &entry.value
                    && let Some(source) = self.engine.rules_query().as_it_last_was(source)
                {
                    entry.value = crate::state::TypedValue::Object(source.into_owned());
                }
                entry
            })
            .collect::<Vec<_>>();
        super::semantic_designations::validate(self.engine, &values)?;
        values
            .iter()
            .enumerate()
            .map(|(index, record)| {
                let value = record.value.try_map_references(
                    |source| self.reference(source),
                    |_| Err(SimulationError::IncompleteKnowledge),
                )?;
                let source = self.cost_source(&record.source)?;
                let duration = super::semantic_designations::duration(
                    self.engine,
                    &record.duration,
                    history,
                    |source| self.reference(source),
                )?;
                let created_at = history.timestamp(record.created_at)?;
                record.try_map_references(
                    |_| Ok(super::SemanticDesignationHandle(index as u64 + 1)),
                    |_| Ok(value.clone()),
                    |_| Ok(source),
                    |_| Ok(created_at),
                    |_| Ok(duration.clone()),
                )
            })
            .collect()
    }

    fn permanent(
        &mut self,
        role: &ObjectRole,
        history: &mut super::semantic_history::History,
        events: &mut PaymentEvents,
    ) -> Result<Option<super::SemanticPermanentState>, SimulationError> {
        let ObjectRole::Permanent(permanent) = role else {
            return Ok(None);
        };
        if permanent.damage.deathtouch_sources.len() > 1024 {
            return Err(SimulationError::WorkBudget);
        }
        if permanent.damage.marked.get() < 0
            || self
                .engine
                .rules_query()
                .player(permanent.base_controller)
                .is_none()
        {
            return Err(SimulationError::InvalidObservation);
        }
        // Timestamp and turn callbacks share one owner while retaining distinct
        // namespaces. Map turns first to avoid aliasing that mutable owner.
        let last_turn = permanent
            .last_declared_attacker_turn
            .as_ref()
            .map(|turn| history.turn(*turn))
            .transpose()?;
        let mapped = permanent.try_map_references(
            |reference| self.reference(reference),
            |timestamp| history.timestamp(*timestamp),
            |event| events.bind(*event),
            |_| last_turn.ok_or(SimulationError::InvalidObservation),
        )?;
        Ok(Some(mapped))
    }

    /// A spell's own printed modifier was locked before its hand-to-stack
    /// move. That prior hand incarnation has no recipient observation epoch.
    /// Bind only proven intrinsic adjustments to the public spell occurrence; leave
    /// other historical cost and payment sources on the normal disclosure path.
    fn intrinsic_spell_cost(
        &self,
        object: ObjectId,
        spell: &crate::state::SpellState,
    ) -> Option<crate::state::LockedCost> {
        if spell.cost.increases.is_empty() && spell.cost.reductions.is_empty() {
            return None;
        }
        let state = self.engine.state();
        let prior = state.objects().get(object).or_else(|| {
            state
                .last_known
                .latest_for(object)
                .and_then(|id| self.engine.rules_query().last_known(id))
                .map(|snapshot| &snapshot.object)
        })?;
        let previous = prior.provenance.prior_object?;
        let profile = super::semantic_intrinsic_costs::IntrinsicSpellCosts::for_card(
            &self.engine.pack,
            prior.representation.card_like()?,
        );
        let before = RulesSource::Object(ObjectReference::Live(previous));
        let after = RulesSource::Object(ObjectReference::Live(object));
        profile.export(&spell.cost, &before, &after)
    }

    fn cost_source(&mut self, source: &RulesSource) -> Result<SemanticCostSource, SimulationError> {
        Ok(match source {
            RulesSource::Object(reference) => match self.ability(reference)? {
                Some(handle) => SemanticCostSource::Ability(handle),
                None => SemanticCostSource::Object(self.reference(reference)?),
            },
            RulesSource::Rule(rule) => SemanticCostSource::Rule(*rule),
            RulesSource::Format(rule) => SemanticCostSource::Format(*rule),
            RulesSource::Ability(instance) => {
                let reference =
                    super::semantic_activation::instance_reference(self.engine, *instance)?;
                match self.ability(&reference)? {
                    Some(handle) => SemanticCostSource::Ability(handle),
                    None => SemanticCostSource::Object(self.reference(&reference)?),
                }
            }
        })
    }

    fn target(&mut self, target: &TargetRef) -> Result<SemanticReferenceTarget, SimulationError> {
        Ok(match *target {
            TargetRef::Player(player) => SemanticReferenceTarget::Player(player),
            TargetRef::Team(team) => SemanticReferenceTarget::Team(team),
            TargetRef::Object(object) if self.is_departed_ability(object) => {
                SemanticReferenceTarget::DepartedAbility
            }
            TargetRef::Object(object) => {
                SemanticReferenceTarget::Object(self.reference(&ObjectReference::Live(object))?)
            }
        })
    }

    /// Whether the object was a stack ability that exists no more. The target
    /// that a recipient root rebuilds has no record at all.
    fn is_departed_ability(&self, object: ObjectId) -> bool {
        let query = self.engine.rules_query();
        query.object(object).is_none()
            && query
                .latest_last_known(object)
                .and_then(|known| query.last_known(known))
                .is_none_or(|known| matches!(known.object.role, ObjectRole::StackAbility(_)))
    }

    /// Binds a retained stack-ability occurrence. Card incarnations, including
    /// retained ones, stay object references.
    fn ability(
        &mut self,
        reference: &ObjectReference,
    ) -> Result<Option<SemanticAbilityHandle>, SimulationError> {
        let mut reference = reference.clone();
        let query = self.engine.rules_query();
        query
            .resume_information_reference(&mut reference)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let ObjectReference::LastKnown(id) = reference else {
            return Ok(None);
        };
        let snapshot = query
            .last_known(id)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        if !matches!(snapshot.object.role, ObjectRole::StackAbility(_)) {
            return Ok(None);
        }
        if let Some(handle) = self.abilities.get(&id) {
            return Ok(Some(*handle));
        }
        if self.pending_abilities.len() >= super::MAX_SIMULATION_PAST_OBJECTS {
            return Err(SimulationError::WorkBudget);
        }
        let handle = SemanticAbilityHandle(self.pending_abilities.len() as u64 + 1);
        self.abilities.insert(id, handle);
        self.pending_abilities.push(id);
        Ok(Some(handle))
    }

    fn live(&self, object: ObjectId) -> Result<SemanticObjectReference, SimulationError> {
        Ok(SemanticObjectReference::Present(
            self.context.bound_object(object)?,
        ))
    }

    fn reference(
        &mut self,
        reference: &ObjectReference,
    ) -> Result<SemanticObjectReference, SimulationError> {
        // Stored snapshots and locked costs can retain an old live incarnation.
        // Production resumption finds only its exact retained information; it
        // never follows component lineage to a current (possibly hidden) card.
        let mut reference = reference.clone();
        self.engine
            .rules_query()
            .resume_information_reference(&mut reference)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let id = match reference {
            ObjectReference::Live(object) => return self.live(object),
            ObjectReference::LastKnown(id) => id,
        };
        if let Some(handle) = self.past.get(&id) {
            return Ok(SemanticObjectReference::Snapshot(*handle));
        }
        if self.pending.len() >= super::MAX_SIMULATION_PAST_OBJECTS {
            return Err(SimulationError::WorkBudget);
        }
        recipient_retained_visible(self.engine, self.context.view.viewer, id)?;
        let handle = SemanticSnapshotHandle(self.pending.len() as u64 + 1);
        self.past.insert(id, handle);
        self.pending.push(id);
        Ok(SemanticObjectReference::Snapshot(handle))
    }
}

/// Scope check only: callers must still redact the retained object through the
/// recipient row projection before exporting any of its fields.
pub(super) fn recipient_retained_visible(
    engine: &MagicEngine,
    viewer: PlayerId,
    id: LastKnownId,
) -> Result<(), SimulationError> {
    engine
        .recipient_retained_state(viewer, id)
        .map(|_| ())
        .ok_or(SimulationError::IncompleteKnowledge)
}

#[path = "semantic_entry_value.rs"]
mod entry_value;

/// A root cannot infer that a stack spell was cast from a hand. The statement
/// has no time of its own, because a root gives its objects other times: it
/// names the first time of the graph, and no reader takes it.
fn state_hand_cast(
    engine: &MagicEngine,
    object: &crate::state::ObjectState,
    designations: &mut Vec<super::SemanticDesignation>,
) {
    use crate::game::cast_record::{ORIGIN_RULE, STATED_CAST_ORIGIN, stated_hand_origin};
    let Some(value) = stated_hand_origin(engine.rules_query(), object) else {
        return;
    };
    let id = designations.len() as u64 + 1;
    designations.push(super::SemanticDesignation {
        id: super::SemanticDesignationHandle(id),
        kind: STATED_CAST_ORIGIN,
        slot: 0,
        value: crate::state::TypedValue::Integer(crate::state::GameInt::new(value)),
        source: super::SemanticCostSource::Rule(ORIGIN_RULE),
        created_at: super::SemanticTimestamp(1),
        duration: crate::state::Duration::Permanent,
    });
}
