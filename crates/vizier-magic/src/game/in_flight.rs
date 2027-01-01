#[path = "in_flight_static_choice.rs"]
mod static_choice;
use vizier_core::{CanonicalHasher, DecisionId, Hash256, ObjectId, StateRevision};

use super::prevention::DamageOrderChoice;
use super::{
    AbilityActivation, CommandOrigin, DamageAffected, DamageInterception, DamageInterceptionOption,
    EngineFault, MagicCommandMeta, ManaAbilityActivation, ObjectGroupChoiceKind,
    PendingReplacementOption, PendingTargetGroup, PendingVariable, Target,
};
use crate::state::{
    CardComponentId, DamageEvent, EffectId, MagicState, ManaKind, ModeId, StackChoices,
    TransactionId,
};

#[path = "in_flight_action.rs"]
mod action;
#[path = "in_flight_bargain.rs"]
mod bargain;
#[path = "in_flight_teamwork.rs"]
mod teamwork;
pub use action::InFlightAction;
#[path = "in_flight_entry_values.rs"]
mod entry_values;
#[path = "in_flight_fence.rs"]
mod fence;
#[path = "in_flight_hash.rs"]
mod hash;
#[cfg(test)]
#[path = "in_flight_kicker_tests.rs"]
pub(crate) mod kicker_tests;
#[cfg(test)]
#[path = "in_flight_multikicker_tests.rs"]
mod multikicker_tests;
#[path = "in_flight_object_group.rs"]
mod object_group;
pub(in crate::game) use object_group::{resume_resolution_object_group, resume_spell_object_group};
#[path = "in_flight_optional_untap.rs"]
mod optional_untap;
#[path = "in_flight_planning.rs"]
mod planning;
#[path = "in_flight_player_choice.rs"]
mod player_choice;
#[path = "in_flight_proliferate.rs"]
mod proliferate;
#[path = "in_flight_replacement.rs"]
mod replacement;
pub(in crate::game) use replacement::suspend_object_group_choice;
#[path = "in_flight_subject_hash.rs"]
mod subject_hash;
#[path = "in_flight_target.rs"]
mod target;
mod venture {
    //! Construct the venture cursor with the decision fence for its actual stage.
    use super::{InFlightAction, InFlightStage, InFlightSubject};
    use crate::state::MagicState;
    use crate::{EngineFault, MagicCommandMeta, VentureOption};
    use vizier_core::PlayerId;
    impl InFlightAction {
        pub(crate) fn for_resolution_venture(
            state: &MagicState,
            meta: MagicCommandMeta,
            subject: InFlightSubject,
            player: PlayerId,
            options: Vec<VentureOption>,
        ) -> Result<Self, EngineFault> {
            Self::new(
                state,
                meta,
                player,
                subject,
                InFlightStage::VentureChoice { options },
            )
        }
    }
}
pub use entry_values::EntryValueProgress;
pub use optional_untap::OptionalUntapProgress;
pub use player_choice::PlayerChoicePurpose;

thread_local! {
    static FENCE_HASHED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static CACHED_FENCE_HASH: std::cell::Cell<Option<(StateRevision, Hash256, u64, Hash256)>> =
        const { std::cell::Cell::new(None) };
}

/// Whether a cursor created or updated now records the state and resume
/// hashes for its fence. A search engine checks every fence except those
/// hashes, so it skips computing SHA-256 on every decision and payment step.
fn fence_hashed() -> bool {
    FENCE_HASHED.with(std::cell::Cell::get)
}

fn cached_fence_hash(state: &MagicState) -> Option<Hash256> {
    CACHED_FENCE_HASH.with(|cached| {
        let (revision, event_chain_hash, memo_epoch, state_hash) = cached.get()?;
        (revision == state.revision
            && event_chain_hash == state.event_chain_hash
            && memo_epoch == state.memo_epoch_value())
        .then_some(state_hash)
    })
}

/// Reuses a verified committed state hash for `InFlightAction::new` while the
/// state's revision, event chain, and memo epoch remain unchanged.
pub(crate) struct CachedFenceHash {
    previous: Option<(StateRevision, Hash256, u64, Hash256)>,
}

impl CachedFenceHash {
    #[must_use]
    pub(crate) fn enter(state: &MagicState, state_hash: Hash256) -> Self {
        let entry = Some((
            state.revision,
            state.event_chain_hash,
            state.memo_epoch_value(),
            state_hash,
        ));
        let previous = CACHED_FENCE_HASH.with(|cached| cached.replace(entry));
        Self { previous }
    }
}

impl Drop for CachedFenceHash {
    fn drop(&mut self) {
        CACHED_FENCE_HASH.with(|cached| cached.set(self.previous));
    }
}

/// Creates and updates cursors without computing state or resume SHA-256
/// hashes while it lives.
pub(crate) struct UnhashedFences {
    previous: bool,
}

impl UnhashedFences {
    #[must_use]
    pub(crate) fn enter() -> Self {
        let previous = FENCE_HASHED.with(|hashed| hashed.replace(false));
        Self { previous }
    }
}

impl Drop for UnhashedFences {
    fn drop(&mut self) {
        FENCE_HASHED.with(|hashed| hashed.set(self.previous));
    }
}

/// A mana ability activated with a cost to pay: what it was activated
/// with, kept while its payment is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuspendedManaAbility {
    pub activation: ManaAbilityActivation,
    /// The optional triggered mana accepted, or `None` for all of it.
    pub triggered_mana: Option<Vec<super::TriggeredManaSelection>>,
    /// Next mana trigger decision, when the activation has not committed yet.
    pub next_mana_trigger: Option<u32>,
    /// Payment to resume after a mana ability activated during resolution.
    pub payment_resume: Option<Box<StackChoices>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InFlightSubject {
    Cast(ObjectId),
    CastBack(ObjectId),
    /// A land play waiting for its as-entry values; selected face is in `cast_face`.
    PlayLand(ObjectId),
    ActivatedAbility(AbilityActivation),
    ResolutionAbility(ObjectId),
    ResolutionSpell(ObjectId),
    /// A card that returns from temporary exile and waits for its entry
    /// answers.
    ReturnEntry(ObjectId),
    SpecialAction(EffectId),
    TurnUntap(ObjectId),
    CombatDamage,
    CombatDamageAssignment,
    /// Paying what declaring attackers or blockers costs (508.1h-j,
    /// 509.1d-f). The declaration is the command that opened the payment.
    CombatDeclaration,
    TurnBoundary,
    TriggerPlacement(crate::state::FlowAddress),
    OpeningHand,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleReplacementProposal {
    Destruction {
        target: ObjectId,
        player: vizier_core::PlayerId,
        prior_objects: Vec<ObjectId>,
    },
    DeathZoneMove {
        target: ObjectId,
        player: vizier_core::PlayerId,
        prior_objects: Vec<ObjectId>,
    },
    LifeGain {
        player: vizier_core::PlayerId,
        amount: i64,
        occurrence: u32,
    },
    /// The creator orders token changes and may decline optional copies.
    TokenCreation {
        player: vizier_core::PlayerId,
        occurrence: u32,
        /// The chosen token or card of an evaluated request.
        input: Option<ObjectId>,
        /// Selected attacking-copy groups. None denotes that group's player.
        groups: Vec<(u32, Option<ObjectId>)>,
    },
    /// The order of the rules that change a number of counters.
    CountedEvent {
        player: vizier_core::PlayerId,
        occurrence: u32,
    },
    Draw {
        player: vizier_core::PlayerId,
        occurrence: u32,
    },
    Turn {
        player: vizier_core::PlayerId,
        extra_turn: bool,
        occurrence: u32,
        source: Option<crate::state::ObjectReference>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleReplacementSelection {
    pub proposal: RuleReplacementProposal,
    pub selected: Option<PendingReplacementOption>,
    /// The applied draw rule, captured before its source can leave or change.
    pub applied_program: Option<vizier_content_magic::ProgramId>,
}

impl RuleReplacementSelection {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        if self
            .selected
            .is_some_and(|option| !option.kind.admits_effect(option.effect.is_some()))
        {
            return false;
        }
        match (&self.proposal, self.selected, self.applied_program) {
            (RuleReplacementProposal::Destruction { .. }, Some(option), None) => {
                option.id > 0 && option.kind.is_destruction_protection()
            }
            (RuleReplacementProposal::DeathZoneMove { .. }, Some(option), None) => {
                option.id > 0 && option.kind.is_death_zone_move()
            }
            (RuleReplacementProposal::LifeGain { amount, .. }, Some(option), None) => {
                *amount > 0
                    && option.id != 0
                    && matches!(
                        option.kind,
                        crate::ReplacementChoiceKind::LifeGainWithDraw
                            | crate::ReplacementChoiceKind::LifeGainAsLoss
                            | crate::ReplacementChoiceKind::LifeGainPrevented
                    )
                    && option.source.is_some()
            }
            (RuleReplacementProposal::TokenCreation { .. }, Some(option), None) => {
                option.id > 0 && option.kind.is_count() && option.source.is_some()
            }
            (RuleReplacementProposal::CountedEvent { .. }, Some(option), None) => {
                option.id != 0
                    && matches!(
                        option.kind,
                        crate::ReplacementChoiceKind::CountMultiplied
                            | crate::ReplacementChoiceKind::CountIncreased
                            | crate::ReplacementChoiceKind::CountHalved
                            | crate::ReplacementChoiceKind::CountOfTokens
                    )
                    && option.source.is_some()
            }
            (
                RuleReplacementProposal::Draw { .. }
                | RuleReplacementProposal::Turn { .. }
                | RuleReplacementProposal::TokenCreation { .. },
                None,
                None,
            ) => true,
            (RuleReplacementProposal::Draw { .. }, Some(option), Some(_)) => {
                option.id != 0
                    && option.kind == crate::ReplacementChoiceKind::SkipDraw
                    && option.source.is_some()
            }
            (RuleReplacementProposal::Turn { .. }, Some(option), None) => {
                option.id != 0
                    && option.kind == crate::ReplacementChoiceKind::SkipTurn
                    && option.source.is_some()
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectGroupChoiceSpec {
    pub source: Option<ObjectId>,
    pub kind: ObjectGroupChoiceKind,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub candidates: Vec<ObjectId>,
}

impl ObjectGroupChoiceSpec {
    /// Candidate order is presentation for an unordered group, not part of
    /// its legal selection domain. A reconstructed root may allocate fresh
    /// object IDs in another order while retaining the same offered set.
    pub(crate) fn same_selection_domain(&self, other: &Self) -> bool {
        self.source == other.source
            && self.kind == other.kind
            && self.minimum == other.minimum
            && self.maximum == other.maximum
            && self.ordered == other.ordered
            && if self.ordered {
                self.candidates == other.candidates
            } else {
                super::object_choice::same_candidate_set(&self.candidates, &other.candidates)
            }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectGroupSelection {
    pub choice: ObjectGroupChoiceSpec,
    pub objects: Vec<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscardPlacementSelection {
    pub source: Option<ObjectId>,
    pub cards: Vec<ObjectId>,
    pub library_top: Vec<ObjectId>,
}

pub use vizier_magic_state::RandomDiscardWitness;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InFlightStage {
    ValueChoice {
        candidates: Vec<crate::state::DecisionValue>,
    },
    CoinFlipDecision {
        target: vizier_core::PlayerId,
        controller: vizier_core::PlayerId,
        stake: i64,
    },
    EntryValues(Box<EntryValueProgress>),
    TriggerOrder {
        candidates: Vec<crate::state::TriggerId>,
    },
    Modes {
        minimum: u32,
        maximum: u32,
        modes: Vec<ModeId>,
        gift: crate::state::GiftPromise,
    },
    Variables {
        variables: Vec<PendingVariable>,
        choices: StackChoices,
    },
    Targets {
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    },
    ObjectChoice {
        candidates: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
    },
    PlayerChoice {
        candidates: Vec<vizier_core::PlayerId>,
        purpose: PlayerChoicePurpose,
    },
    TapStateChoice {
        target: ObjectId,
        optional_untap: Option<OptionalUntapProgress>,
    },
    TextWordChoice {
        target: ObjectId,
        domain: vizier_content_magic::TextWordDomain,
    },
    ManaAbilityChoice {
        lands: Vec<ObjectId>,
    },
    DamageOrder {
        proposal: DamageEvent,
        choices: Vec<DamageInterception>,
        affected: DamageAffected,
        options: Vec<DamageInterceptionOption>,
    },
    ReplacementChoice {
        proposal: RuleReplacementProposal,
        options: Vec<PendingReplacementOption>,
    },
    ObjectGroupChoice {
        source: Option<ObjectId>,
        kind: ObjectGroupChoiceKind,
        minimum: u32,
        maximum: u32,
        ordered: bool,
        candidates: Vec<ObjectId>,
    },
    VentureChoice {
        options: Vec<crate::VentureOption>,
    },
    ProliferateChoice {
        objects: Vec<ObjectId>,
        players: Vec<vizier_core::PlayerId>,
    },
    ComponentChoice {
        source: Option<ObjectId>,
        candidates: Vec<CardComponentId>,
        chosen: Option<CardComponentId>,
    },
    DiscardPlacementChoice {
        source: Option<ObjectId>,
        cards: Vec<ObjectId>,
    },
    Payment(StackChoices),
}

impl InFlightAction {
    pub(crate) fn after_boundary(
        state: &MagicState,
        mut meta: MagicCommandMeta,
        subject: InFlightSubject,
        player: vizier_core::PlayerId,
        decision_stage: InFlightStage,
    ) -> Result<Self, EngineFault> {
        meta.base_revision = state.revision;
        Self::new(state, meta, player, subject, decision_stage)
    }

    pub(crate) fn for_trigger_order(
        state: &MagicState,
        mut meta: MagicCommandMeta,
        player: vizier_core::PlayerId,
        candidates: Vec<crate::state::TriggerId>,
    ) -> Result<Self, EngineFault> {
        meta.base_revision = state.revision;
        Self::new(
            state,
            meta,
            player,
            InFlightSubject::TriggerPlacement(crate::state::FlowAddress {
                game: state.active_game_id(),
                flow: super::query::active_flow_id(state),
            }),
            InFlightStage::TriggerOrder { candidates },
        )
    }
    pub(crate) fn for_subject_modes(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        minimum: u32,
        maximum: u32,
        modes: Vec<ModeId>,
    ) -> Result<Self, EngineFault> {
        Self::for_subject_modes_with_player(
            state,
            meta,
            subject,
            meta.player,
            minimum,
            maximum,
            modes,
        )
    }
    pub(crate) fn for_subject_modes_with_player(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        decision_player: vizier_core::PlayerId,
        minimum: u32,
        maximum: u32,
        modes: Vec<ModeId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                gift: crate::state::GiftPromise::Unannounced,
            },
        )
    }

    pub(crate) fn for_spell_resolution_modes(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        modes: Vec<ModeId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionSpell(object),
            InFlightStage::Modes {
                minimum: 1,
                maximum: 1,
                modes,
                gift: crate::state::GiftPromise::Unannounced,
            },
        )
    }

    pub(crate) fn for_cast_variables(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        variables: Vec<PendingVariable>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            meta.player,
            subject,
            InFlightStage::Variables {
                variables,
                choices: StackChoices::default(),
            },
        )
    }

    pub(crate) fn for_subject_variables_with_player(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        decision_player: vizier_core::PlayerId,
        variables: Vec<PendingVariable>,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::Variables { variables, choices },
        )
    }

    pub(crate) fn for_activation_variables(
        state: &MagicState,
        meta: MagicCommandMeta,
        activation: AbilityActivation,
        variables: Vec<PendingVariable>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            meta.player,
            InFlightSubject::ActivatedAbility(activation),
            InFlightStage::Variables {
                variables,
                choices: StackChoices::default(),
            },
        )
    }

    pub(crate) fn for_resolution_variables(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        variables: Vec<PendingVariable>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionAbility(object),
            InFlightStage::Variables {
                variables,
                choices: StackChoices::default(),
            },
        )
    }

    pub(crate) fn for_spell_resolution_variables(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        variables: Vec<PendingVariable>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionSpell(object),
            InFlightStage::Variables {
                variables,
                choices: StackChoices::default(),
            },
        )
    }

    pub(crate) fn for_spell_resolution_targets(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionSpell(object),
            InFlightStage::Targets { groups, choices },
        )
    }

    pub(crate) fn for_trigger_targets(
        state: &MagicState,
        mut meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        meta.base_revision = state.revision;
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionAbility(object),
            InFlightStage::Targets { groups, choices },
        )
    }

    pub(crate) fn for_resolution_ability_targets(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionAbility(object),
            InFlightStage::Targets { groups, choices },
        )
    }

    pub(crate) fn for_payment_cast(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::for_payment_cast_subject(state, meta, InFlightSubject::Cast(object), choices)
    }

    pub(crate) fn for_payment_cast_subject(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::for_payment_cast_subject_with_player(state, meta, subject, meta.player, choices)
    }

    pub(crate) fn for_payment_cast_subject_with_player(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        decision_player: vizier_core::PlayerId,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::Payment(choices),
        )
    }

    pub(crate) fn for_payment_activation(
        state: &MagicState,
        meta: MagicCommandMeta,
        activation: AbilityActivation,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            meta.player,
            InFlightSubject::ActivatedAbility(activation),
            InFlightStage::Payment(choices),
        )
    }

    pub(crate) fn for_payment_combat_declaration(
        state: &MagicState,
        meta: MagicCommandMeta,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            meta.player,
            InFlightSubject::CombatDeclaration,
            InFlightStage::Payment(StackChoices::default()),
        )
    }

    pub(crate) fn for_payment_special_action(
        state: &MagicState,
        meta: MagicCommandMeta,
        effect: EffectId,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            meta.player,
            InFlightSubject::SpecialAction(effect),
            InFlightStage::Payment(choices),
        )
    }

    pub(crate) fn for_resolution_payment(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionAbility(object),
            InFlightStage::Payment(choices),
        )
    }

    pub(crate) fn for_spell_resolution_payment(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        choices: StackChoices,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionSpell(object),
            InFlightStage::Payment(choices),
        )
    }

    pub(crate) fn for_resolution_object_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<ObjectId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionAbility(object),
            InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
        )
    }

    pub(crate) fn for_resolution_value_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<crate::state::DecisionValue>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionAbility(object),
            InFlightStage::ValueChoice { candidates },
        )
    }

    pub(crate) fn for_resolution_player_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<vizier_core::PlayerId>,
    ) -> Result<Self, EngineFault> {
        Self::for_player_choice(
            state,
            meta,
            InFlightSubject::ResolutionAbility(object),
            decision_player,
            candidates,
            PlayerChoicePurpose::ResolutionOpponent,
        )
    }

    pub(crate) fn for_spell_resolution_object_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<ObjectId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionSpell(object),
            InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
        )
    }

    pub(crate) fn for_untap_object_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        source: ObjectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::TurnUntap(source),
            InFlightStage::ObjectChoice { candidates, chosen },
        )
    }

    pub(crate) fn for_special_object_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        effect: EffectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<ObjectId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::SpecialAction(effect),
            InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
        )
    }

    pub(crate) fn continue_legend_choice(
        &mut self,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
    ) -> Result<(), EngineFault> {
        if self.subject != InFlightSubject::TurnBoundary
            || !matches!(
                self.stage,
                InFlightStage::ObjectChoice { .. }
                    | InFlightStage::ReplacementChoice {
                        proposal: RuleReplacementProposal::Destruction { .. },
                        ..
                    }
            )
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.stage = InFlightStage::ObjectChoice { candidates, chosen };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    /// A choice of a player that the turn boundary asks next.
    pub(crate) fn continue_boundary_player_choice(
        &mut self,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<vizier_core::PlayerId>,
        purpose: PlayerChoicePurpose,
    ) -> Result<(), EngineFault> {
        if self.subject != InFlightSubject::TurnBoundary {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.stage = InFlightStage::PlayerChoice {
            candidates,
            purpose,
        };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn continue_special_object_choice(
        &mut self,
        effect: EffectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
    ) -> Result<(), EngineFault> {
        if self.subject != InFlightSubject::SpecialAction(effect)
            || !matches!(self.stage, InFlightStage::ObjectChoice { .. })
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.stage = InFlightStage::ObjectChoice { candidates, chosen };
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn continue_untap_object_choice(
        &mut self,
        decision_player: vizier_core::PlayerId,
        source: ObjectId,
        candidates: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
    ) -> Result<(), EngineFault> {
        if !matches!(
            self.subject,
            InFlightSubject::TurnUntap(_) | InFlightSubject::TurnBoundary
        ) || !matches!(
            self.stage,
            InFlightStage::ObjectChoice { .. }
                | InFlightStage::ReplacementChoice { .. }
                | InFlightStage::ObjectGroupChoice { .. }
                | InFlightStage::DiscardPlacementChoice { .. }
        ) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.subject = InFlightSubject::TurnUntap(source);
        self.stage = InFlightStage::ObjectChoice { candidates, chosen };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn continue_spell_resolution_object_choice(
        &mut self,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
    ) -> Result<(), EngineFault> {
        if self.subject != InFlightSubject::ResolutionSpell(object)
            || !matches!(self.stage, InFlightStage::ObjectChoice { .. })
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.stage = InFlightStage::ObjectChoice { candidates, chosen };
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn continue_ability_object_choice(
        &mut self,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
    ) -> Result<(), EngineFault> {
        if self.subject != InFlightSubject::ResolutionAbility(object)
            || !matches!(self.stage, InFlightStage::ObjectChoice { .. })
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.stage = InFlightStage::ObjectChoice { candidates, chosen };
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn for_resolution_tap_state_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        decision_player: vizier_core::PlayerId,
        target: ObjectId,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::TapStateChoice {
                target,
                optional_untap: None,
            },
        )
    }

    pub(crate) fn for_resolution_text_word_choice_subject(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        decision_player: vizier_core::PlayerId,
        target: ObjectId,
        domain: vizier_content_magic::TextWordDomain,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::TextWordChoice { target, domain },
        )
    }

    pub(crate) fn for_spell_resolution_mana_ability_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        lands: Vec<ObjectId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            InFlightSubject::ResolutionSpell(object),
            InFlightStage::ManaAbilityChoice { lands },
        )
    }

    pub(super) fn for_damage_order(
        state: &MagicState,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        choice: &DamageOrderChoice,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            choice.player,
            subject,
            InFlightStage::DamageOrder {
                proposal: choice.proposal.clone(),
                choices: choice.choices.clone(),
                affected: choice.affected,
                options: choice.options.clone(),
            },
        )
    }

    pub(crate) fn continue_damage_order(
        &mut self,
        decision_player: vizier_core::PlayerId,
        proposal: DamageEvent,
        choices: Vec<DamageInterception>,
        affected: DamageAffected,
        options: Vec<DamageInterceptionOption>,
    ) -> Result<(), EngineFault> {
        let direct_damage_choice = matches!(
            self.stage,
            InFlightStage::DamageOrder { .. } | InFlightStage::ObjectChoice { .. }
        );
        let answered_group_payment = matches!(self.stage, InFlightStage::ObjectGroupChoice { .. })
            && !self.batch_optional_payment_answers.is_empty();
        if !(direct_damage_choice || answered_group_payment) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.stage = InFlightStage::DamageOrder {
            proposal,
            choices,
            affected,
            options,
        };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn select_damage_interception(
        &mut self,
        selected: DamageInterception,
    ) -> Result<(), EngineFault> {
        match &mut self.stage {
            InFlightStage::DamageOrder {
                choices, options, ..
            } => {
                if !options.iter().any(|option| option.interception == selected) {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                choices.push(selected);
            }
            _ => return Err(EngineFault::InvalidInFlightCursor),
        }
        self.refresh_hash();
        Ok(())
    }

    fn new(
        state: &MagicState,
        meta: MagicCommandMeta,
        decision_player: vizier_core::PlayerId,
        subject: InFlightSubject,
        phase: InFlightStage,
    ) -> Result<Self, EngineFault> {
        let stage_tag = phase.tag();
        let decision = decision_id(state.next_transaction, stage_tag)?;
        let decision_revision = state
            .revision
            .0
            .checked_add(1)
            .map(StateRevision)
            .ok_or(EngineFault::DecisionRevisionOverflow)?;
        let mut value = Self {
            meta,
            address: state.active_flow_address(),
            decision_player,
            subject,
            cast_face: None,
            cast_choices: StackChoices::default(),
            stage: phase,
            evaluation: None,
            assist: None,
            activated_mana_abilities: Vec::new(),
            source_mana_rewards: std::collections::BTreeMap::default(),
            activated_special_mana: Vec::new(),
            spent_floating: Vec::new(),
            mana_ability: None,
            object_group_selections: Vec::new(),
            batch_optional_payment_answers: Vec::new(),
            discard_placement_selections: Vec::new(),
            random_discard_witnesses: Vec::new(),
            boundary_damage: None,
            rule_replacement_selections: Vec::new(),
            decision,
            decision_revision,
            base_event: state.next_event,
            base_transaction: state.next_transaction,
            base_event_chain_hash: state.event_chain_hash,
            base_state_hash: if fence_hashed() {
                cached_fence_hash(state).unwrap_or_else(|| state.canonical_hash())
            } else {
                Hash256::ZERO
            },
            rng_checkpoint: state.rng,
            resume_hash: Hash256::ZERO,
        };
        value.refresh_hash();
        Ok(value)
    }

    pub(super) fn mana_trigger_parent(&self) -> Result<Option<Self>, EngineFault> {
        let Some(choices) = self
            .mana_ability
            .as_deref()
            .and_then(|mana| mana.payment_resume.as_deref())
        else {
            return Ok(None);
        };
        let mut parent = self.clone();
        parent.mana_ability = None;
        parent.begin_payment(choices.clone())?;
        Ok(Some(parent))
    }

    pub(super) fn advance_mana_trigger(
        &mut self,
        mana_ability: SuspendedManaAbility,
        modes: Vec<ModeId>,
    ) -> Result<(), EngineFault> {
        self.stage = InFlightStage::Modes {
            minimum: 1,
            maximum: 1,
            modes,
            gift: crate::state::GiftPromise::Unannounced,
        };
        self.mana_ability = Some(Box::new(mana_ability));
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn begin_payment(&mut self, choices: StackChoices) -> Result<(), EngineFault> {
        self.stage = InFlightStage::Payment(choices);
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn begin_payment_for_player(
        &mut self,
        decision_player: vizier_core::PlayerId,
        choices: StackChoices,
    ) -> Result<(), EngineFault> {
        self.decision_player = decision_player;
        self.begin_payment(choices)
    }

    pub(crate) fn begin_variables(
        &mut self,
        variables: Vec<PendingVariable>,
        choices: StackChoices,
    ) -> Result<(), EngineFault> {
        self.stage = InFlightStage::Variables { variables, choices };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn continue_resolution_object_choice(
        &mut self,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<ObjectId>,
    ) -> Result<(), EngineFault> {
        // A resolving-object sentinel is an optional prompt, not an inspected
        // region member. Retain its transaction and advance the decision fence.
        let follows_optional = matches!(&self.stage,
            InFlightStage::ObjectChoice { candidates, chosen }
                if candidates.as_slice() == [object] && chosen.is_empty());
        if self.subject != InFlightSubject::ResolutionAbility(object)
            || !(follows_optional
                || matches!(
                    self.stage,
                    InFlightStage::Payment(_) | InFlightStage::PlayerChoice { .. }
                ))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.stage = InFlightStage::ObjectChoice {
            candidates,
            chosen: Vec::new(),
        };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn continue_resolution_player_choice(
        &mut self,
        object: ObjectId,
        decision_player: vizier_core::PlayerId,
        candidates: Vec<vizier_core::PlayerId>,
    ) -> Result<(), EngineFault> {
        if self.subject != InFlightSubject::ResolutionAbility(object)
            || !matches!(self.stage, InFlightStage::Payment(_))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.decision_player = decision_player;
        self.stage = InFlightStage::PlayerChoice {
            candidates,
            purpose: PlayerChoicePurpose::ResolutionOpponent,
        };
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn record_buyback(&mut self) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if choices.buyback_paid {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        choices.buyback_paid = true;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn record_splice(
        &mut self,
        splice: crate::state::SplicedText,
    ) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if splice.announcement_source.is_none()
            || choices
                .splices()
                .iter()
                .any(|prior| prior.announcement_source == splice.announcement_source)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        choices.extras_mut().splices.push(splice);
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn record_replicate(
        &mut self,
        ability: vizier_content_magic::AbilityDefId,
    ) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        let count = choices
            .extras_mut()
            .replicate_payments
            .entry(ability)
            .or_default();
        *count = count
            .checked_add(1)
            .filter(|n| *n <= u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn record_kicker(&mut self, repeatable: bool) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if !repeatable && choices.first_kicks() > 0 {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        choices.times_kicked = choices
            .times_kicked
            .checked_add(1)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn record_second_kicker(&mut self) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if choices.second_kicker == crate::state::SecondKickerPayment::Paid {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        choices.times_kicked = choices
            .times_kicked
            .checked_add(1)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        choices.second_kicker = crate::state::SecondKickerPayment::Paid;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn record_source(
        &mut self,
        activation: ManaAbilityActivation,
        repeats: bool,
    ) -> Result<(), EngineFault> {
        if !matches!(self.stage, InFlightStage::Payment(_))
            || !repeats
                && self.activated_mana_abilities.iter().any(|selected| {
                    super::payment::delve::source_key(*selected)
                        == super::payment::delve::source_key(activation)
                })
        {
            return Err(EngineFault::InvalidInFlightSource);
        }
        self.activated_mana_abilities.push(activation);
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(super) fn clear_mana_sources(&mut self) {
        self.activated_mana_abilities.clear();
        self.source_mana_rewards.clear();
    }

    pub(crate) fn record_forced_mana_ability(
        &mut self,
        activation: ManaAbilityActivation,
    ) -> Result<(), EngineFault> {
        let InFlightStage::ManaAbilityChoice { lands } = &self.stage else {
            return Err(EngineFault::InvalidInFlightSource);
        };
        if !lands.contains(&activation.source)
            || self
                .activated_mana_abilities
                .iter()
                .any(|selected| selected.source == activation.source)
        {
            return Err(EngineFault::InvalidInFlightSource);
        }
        self.activated_mana_abilities.push(activation);
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn record_special_source(&mut self, effect: EffectId) -> Result<(), EngineFault> {
        if !matches!(self.stage, InFlightStage::Payment(_)) {
            return Err(EngineFault::InvalidInFlightSource);
        }
        self.activated_special_mana.push(effect);
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    /// Records one mana of the pool's unit `unit` as chosen for this payment.
    pub(crate) fn record_floating(&mut self, unit: u32) -> Result<(), EngineFault> {
        if !matches!(self.stage, InFlightStage::Payment(_)) {
            return Err(EngineFault::InvalidInFlightSource);
        }
        self.spent_floating.push(unit);
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn record_sacrifice(&mut self, object: ObjectId) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightSource);
        };
        // Cost eligibility owns uniqueness: a nonconsuming behold witness
        // may be selected again for a separate sacrifice cost.
        choices
            .ordered_objects
            .push(crate::state::ObjectReference::Live(object));
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn record_counter_pick(
        &mut self,
        pick: crate::state::CounterPick,
    ) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightSource);
        };
        choices.extras_mut().counter_picks.push(pick);
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    /// Puts the chosen cost objects in `ordered`, which holds the same ones.
    pub(crate) fn order_sacrifices(
        &mut self,
        ordered: Vec<crate::state::ObjectReference>,
    ) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightSource);
        };
        choices.ordered_objects = ordered;
        self.refresh_hash();
        Ok(())
    }

    fn bump_decision_revision(&mut self) -> Result<(), EngineFault> {
        self.decision_revision = self
            .decision_revision
            .0
            .checked_add(1)
            .map(StateRevision)
            .ok_or(EngineFault::DecisionRevisionOverflow)?;
        Ok(())
    }

    /// Recomputes the resume fence after an intentional edit. Checkpoint tests
    /// use it to reach semantic validation; restore still checks every field.
    /// Inside an `UnhashedFences` search scope the SHA-256 digest is deferred
    /// and represented by `Hash256::ZERO` until explicitly requested.
    #[doc(hidden)]
    pub fn refresh_hash(&mut self) {
        self.resume_hash = if fence_hashed() {
            self.calculate_hash()
        } else {
            Hash256::ZERO
        };
    }

    /// Returns the canonical resume fence hash, computing it on demand when
    /// deferred in search mode.
    #[must_use]
    pub(crate) fn resolved_resume_hash(&self) -> Hash256 {
        if self.resume_hash == Hash256::ZERO {
            self.calculate_hash()
        } else {
            self.resume_hash
        }
    }

    pub(crate) fn materialize_deferred_hashes(&mut self, state: &MagicState) {
        if self.base_state_hash == Hash256::ZERO {
            self.base_state_hash = state.canonical_hash();
        }
        if self.resume_hash == Hash256::ZERO {
            self.resume_hash = self.calculate_hash();
        }
    }

    /// Whether the resume fence covers the cursor as it stands.
    pub(in crate::game) fn fence_holds(&self) -> bool {
        self.resume_hash == self.calculate_hash()
    }

    fn calculate_hash(&self) -> Hash256 {
        hash::calculate_hash(self)
    }
}

pub(in crate::game) fn hash_optional_mana_pick(
    hash: &mut CanonicalHasher,
    value: Option<crate::state::ManaPick>,
) {
    match value {
        None => hash.tag(0),
        Some(pick) => pick.hash(hash),
    }
}

pub(in crate::game) fn hash_optional_mana_kind(
    hash: &mut CanonicalHasher,
    value: Option<ManaKind>,
) {
    hash.tag(match value {
        None => 0,
        Some(ManaKind::White) => 1,
        Some(ManaKind::Blue) => 2,
        Some(ManaKind::Black) => 3,
        Some(ManaKind::Red) => 4,
        Some(ManaKind::Green) => 5,
        Some(ManaKind::Colorless) => 6,
    });
}

impl InFlightAction {
    #[must_use]
    pub(crate) fn matches_resume_meta(&self, meta: MagicCommandMeta) -> bool {
        self.meta.match_id == meta.match_id
            && self.meta.command_id == meta.command_id
            && self.meta.base_revision == meta.base_revision
    }
}

include!("in_flight_stage_tags.rs");

#[path = "in_flight_hash_tail.rs"]
mod hash_tail;
#[allow(
    clippy::wildcard_imports,
    reason = "this private hashing shard supplies local helpers only"
)]
use hash_tail::*;
