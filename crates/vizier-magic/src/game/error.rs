use std::fmt;

use vizier_core::{ArenaError, RngError};

use crate::state::{BuildError, EventApplyError, StateValidationError, ZoneChangeError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupError {
    StartingLifeNotPositive,
    PlayersNotDistinct,
    OpeningHandExceedsDeck,
    DuplicatePlayerDeck,
    DeckTopologyMismatch,
    UnknownDefinition,
    AnteRequired,
    InvalidAnteSelection,
    InvalidOpeningPermanent,
    InvalidOpeningEmblem,
    InvalidCompanion,
    Build(BuildError),
    State(StateValidationError),
    Arena(ArenaError),
    Rng(RngError),
    IdentityEpochOverflow,
    ZoneChange(ZoneChangeError),
    ShuffleRejected(CommandRejection),
    ShuffleFaulted(EngineFault),
    UnexpectedShuffleOutcome,
    DeckSizeExceedsRngDomain,
    ShuffleIndexOverflow,
}

impl fmt::Display for SetupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StartingLifeNotPositive => formatter.write_str("starting life must be positive"),
            Self::PlayersNotDistinct => formatter.write_str("players must be distinct"),
            Self::OpeningHandExceedsDeck => formatter.write_str("opening hand exceeds deck"),
            Self::DuplicatePlayerDeck => formatter.write_str("duplicate player deck"),
            Self::DeckTopologyMismatch => {
                formatter.write_str("decks do not match topology players")
            }
            Self::UnknownDefinition => formatter.write_str("deck contains an unknown definition"),
            Self::InvalidAnteSelection => formatter.write_str("invalid selected opening ante card"),
            Self::InvalidCompanion => formatter.write_str("invalid pregame companion declaration"),
            Self::InvalidOpeningPermanent => formatter.write_str("invalid opening permanent"),
            Self::InvalidOpeningEmblem => formatter.write_str("invalid opening emblem"),
            Self::AnteRequired => formatter.write_str("deck contains a card that requires ante"),
            Self::Build(error) => write!(formatter, "base state construction: {error}"),
            Self::State(error) => write!(formatter, "setup state validation: {error}"),
            Self::Arena(error) => write!(formatter, "setup arena allocation: {error}"),
            Self::Rng(error) => write!(formatter, "setup shuffle RNG: {error}"),
            Self::IdentityEpochOverflow => formatter.write_str("identity epoch overflow"),
            Self::ZoneChange(error) => write!(formatter, "opening-hand zone change: {error}"),
            Self::ShuffleRejected(error) => write!(formatter, "setup shuffle rejected: {error}"),
            Self::ShuffleFaulted(error) => write!(formatter, "setup shuffle faulted: {error}"),
            Self::UnexpectedShuffleOutcome => formatter.write_str("setup shuffle did not commit"),
            Self::DeckSizeExceedsRngDomain => formatter.write_str("deck size exceeds RNG domain"),
            Self::ShuffleIndexOverflow => formatter.write_str("shuffle index exceeds usize"),
        }
    }
}

impl std::error::Error for SetupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Build(error) => Some(error),
            Self::State(error) => Some(error),
            Self::Arena(error) => Some(error),
            Self::Rng(error) => Some(error),
            Self::ZoneChange(error) => Some(error),
            Self::ShuffleRejected(error) => Some(error),
            Self::ShuffleFaulted(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    NonContiguousRevision,
    InconsistentBatch,
    EventApply(EventApplyError),
    HashMismatch,
}

impl fmt::Display for ReplayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonContiguousRevision => {
                formatter.write_str("replay batch revision is not contiguous")
            }
            Self::InconsistentBatch => formatter.write_str("replay batch envelope is inconsistent"),
            Self::EventApply(error) => write!(formatter, "replay event application: {error}"),
            Self::HashMismatch => formatter.write_str("replay hash mismatch"),
        }
    }
}

impl std::error::Error for ReplayError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::EventApply(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineRestoreError {
    InvalidInitialDomain(StateValidationError),
    InvalidJournalBaseDomain(StateValidationError),
    InvalidDomain(StateValidationError),
    ReplayHeaderMismatch,
    Replay(ReplayError),
    ReplayMismatch,
    ProjectionMetadata,
    InFlight(EngineFault),
    BoundaryWork(EngineFault),
}

impl fmt::Display for EngineRestoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInitialDomain(error) => {
                write!(formatter, "invalid initial state: {error}")
            }
            Self::InvalidJournalBaseDomain(error) => {
                write!(formatter, "invalid journal base state: {error}")
            }
            Self::InvalidDomain(error) => write!(formatter, "invalid current state: {error}"),
            Self::ReplayHeaderMismatch => formatter.write_str("replay header mismatch"),
            Self::Replay(error) => write!(formatter, "replay failed: {error}"),
            Self::ReplayMismatch => formatter.write_str("replayed state does not match checkpoint"),
            Self::ProjectionMetadata => {
                formatter.write_str("checkpoint projection metadata disagrees with its journal")
            }
            Self::InFlight(error) => write!(formatter, "invalid suspended command: {error}"),
            Self::BoundaryWork(error) => write!(formatter, "invalid boundary work: {error}"),
        }
    }
}

impl std::error::Error for EngineRestoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidInitialDomain(error)
            | Self::InvalidJournalBaseDomain(error)
            | Self::InvalidDomain(error) => Some(error),
            Self::Replay(error) => Some(error),
            Self::InFlight(error) | Self::BoundaryWork(error) => Some(error),
            Self::ReplayHeaderMismatch | Self::ReplayMismatch | Self::ProjectionMetadata => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandRejection {
    AttackDeclarationUnavailable,
    BlockDeclarationUnavailable,
    CannotCastLand,
    CastTimingRestriction,
    CannotPay,
    CombatDamageAssignmentUnavailable,
    CombatDamageOverflow,
    CombatDamageTotal,
    CommandIdPayloadMismatch,
    DecisionPending,
    DuplicateCombatDamageRecipient,
    GameEnded,
    IllegalAttacker,
    IllegalBlocker,
    IllegalCombatDamageAssignment,
    IllegalCombatDamageRecipient,
    IllegalDamageInterceptionDecision,
    IllegalDefender,
    IllegalModeDecision,
    IllegalManaAbilityDecision,
    IllegalObjectDecision,
    IllegalPaymentDecision,
    IllegalTargetDecision,
    IllegalVariableDecision,
    IncompleteCombatDamageAssignment,
    InvalidActor,
    InvalidInFlightCast,
    LandLimit,
    LandTiming,
    ManaSourceUnavailable,
    NoLegalTargets,
    NoPendingCommand,
    NoPendingDecision,
    NoPriority,
    NotCard,
    NotDefendingPlayer,
    NotInHand,
    NotLand,
    NotManaLand,
    OpeningHandAlreadyKept,
    OpeningHandClosed,
    PriorityUnavailable,
    SorceryTiming,
    StaleRevision,
    TargetContextChanged,
    UnknownAbility,
    UnknownObject,
    UnknownPaymentSource,
    UnknownPlayer,
    WrongMatch,
}

impl CommandRejection {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::AttackDeclarationUnavailable => "attack_declaration_unavailable",
            Self::BlockDeclarationUnavailable => "block_declaration_unavailable",
            Self::CannotCastLand => "cannot_cast_land",
            Self::CastTimingRestriction => "cast_timing_restriction",
            Self::CannotPay => "cannot_pay",
            Self::CombatDamageAssignmentUnavailable => "combat_damage_assignment_unavailable",
            Self::CombatDamageOverflow => "combat_damage_overflow",
            Self::CombatDamageTotal => "combat_damage_total",
            Self::CommandIdPayloadMismatch => "command_id_payload_mismatch",
            Self::DecisionPending => "decision_pending",
            Self::DuplicateCombatDamageRecipient => "duplicate_combat_damage_recipient",
            Self::GameEnded => "game_ended",
            Self::IllegalAttacker => "illegal_attacker",
            Self::IllegalBlocker => "illegal_blocker",
            Self::IllegalCombatDamageAssignment => "illegal_combat_damage_assignment",
            Self::IllegalCombatDamageRecipient => "illegal_combat_damage_recipient",
            Self::IllegalDamageInterceptionDecision => "illegal_damage_interception_decision",
            Self::IllegalDefender => "illegal_defender",
            Self::IllegalModeDecision => "illegal_mode_decision",
            Self::IllegalManaAbilityDecision => "illegal_mana_ability_decision",
            Self::IllegalObjectDecision => "illegal_object_decision",
            Self::IllegalPaymentDecision => "illegal_payment_decision",
            Self::IllegalTargetDecision => "illegal_target_decision",
            Self::IllegalVariableDecision => "illegal_variable_decision",
            Self::IncompleteCombatDamageAssignment => "incomplete_combat_damage_assignment",
            Self::InvalidActor => "invalid_actor",
            Self::InvalidInFlightCast => "invalid_in_flight_cast",
            Self::LandLimit => "land_limit",
            Self::LandTiming => "land_timing",
            Self::ManaSourceUnavailable => "mana_source_unavailable",
            Self::NoLegalTargets => "no_legal_targets",
            Self::NoPendingCommand => "no_pending_command",
            Self::NoPendingDecision => "no_pending_decision",
            Self::NoPriority => "no_priority",
            Self::NotCard => "not_card",
            Self::NotDefendingPlayer => "not_defending_player",
            Self::NotInHand => "not_in_hand",
            Self::NotLand => "not_land",
            Self::NotManaLand => "not_mana_land",
            Self::OpeningHandAlreadyKept => "opening_hand_already_kept",
            Self::OpeningHandClosed => "opening_hand_closed",
            Self::PriorityUnavailable => "priority_unavailable",
            Self::SorceryTiming => "sorcery_timing",
            Self::StaleRevision => "stale_revision",
            Self::TargetContextChanged => "target_context_changed",
            Self::UnknownAbility => "unknown_ability",
            Self::UnknownObject => "unknown_object",
            Self::UnknownPaymentSource => "unknown_payment_source",
            Self::UnknownPlayer => "unknown_player",
            Self::WrongMatch => "wrong_match",
        }
    }
}

impl fmt::Display for CommandRejection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for CommandRejection {}

// Fieldless, so a fault can be both reported and kept beside the state it
// was raised from without cloning at every call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineFault {
    AbilityDefinition,
    AbilityProgram,
    Arena,
    AttackCountOverflow,
    CombatBlocker,
    CombatDamageStep,
    CombatDamageStepMissing,
    CombatHasNoDefender,
    CombatMissing,
    CombatPower,
    CombatStage,
    CombatToughness,
    CreatureOwner,
    DecisionIdOverflow,
    DecisionRevisionOverflow,
    DecisionRouting,
    DrawCountOverflow,
    DrawPlayer,
    EffectIdentity,
    EmptyEventTransaction,
    EmptyStateBasedEvent,
    EmptyTriggerEvent,
    EventApply,
    InFlightFenceMismatch,
    InFlightResumeHashMismatch,
    InvalidInFlightChoices,
    InvalidInFlightCast,
    InvalidInFlightCursor,
    InvalidInFlightModes,
    InvalidInFlightSource,
    InvalidInFlightSources,
    InvalidInFlightTargets,
    InvalidInFlightVariables,
    InvalidResolutionEffect,
    InvalidStackRole,
    LandCountOverflow,
    LifeOverflow,
    ManaAbilityEffect,
    ManaAbilityPlayer,
    ManaAbilityProgram,
    ManaAbilityShape,
    MissingSpellProgram,
    PaymentProjection,
    ProgramEvaluation,
    Proposal,
    RevisionOverflow,
    SpellCountOverflow,
    SpellController,
    SpellDefinition,
    SpellOwner,
    StackObject,
    StateBasedIterationOverflow,
    StepOrdinalOverflow,
    TriggerPlayer,
    TriggerConditionProgramUnhandled,
    TurnOverflow,
    UnsupportedCombatRecipient,
    UnsupportedManaCost,
    UnsupportedSpellProgram,
    UnsupportedTeamTarget,
    UnsupportedTriggerEffect,
    UnsupportedTurnBoundary,
    ZeroStateBasedWorkBudget,
    ZoneTriggerMissingMetadata,
    ZoneTriggerRegion,
    ZoneChange,
    Characteristics,
    VariableRangeOverflow,
}

impl EngineFault {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::AbilityDefinition => "ability_definition",
            Self::AbilityProgram => "ability_program",
            Self::Arena => "arena",
            Self::AttackCountOverflow => "attack_count_overflow",
            Self::CombatBlocker => "combat_blocker",
            Self::CombatDamageStep => "combat_damage_step",
            Self::CombatDamageStepMissing => "combat_damage_step_missing",
            Self::CombatHasNoDefender => "combat_has_no_defender",
            Self::CombatMissing => "combat_missing",
            Self::CombatPower => "combat_power",
            Self::CombatStage => "combat_stage",
            Self::CombatToughness => "combat_toughness",
            Self::CreatureOwner => "creature_owner",
            Self::DecisionIdOverflow => "decision_id_overflow",
            Self::DecisionRevisionOverflow => "decision_revision_overflow",
            Self::DecisionRouting => "decision_routing",
            Self::DrawCountOverflow => "draw_count_overflow",
            Self::DrawPlayer => "draw_player",
            Self::EffectIdentity => "effect_identity",
            Self::EmptyEventTransaction => "empty_event_transaction",
            Self::EmptyStateBasedEvent => "empty_state_based_event",
            Self::EmptyTriggerEvent => "empty_trigger_event",
            Self::EventApply => "event_apply",
            Self::InFlightFenceMismatch => "in_flight_fence_mismatch",
            Self::InFlightResumeHashMismatch => "in_flight_resume_hash_mismatch",
            Self::InvalidInFlightChoices => "invalid_in_flight_choices",
            Self::InvalidInFlightCast => "invalid_in_flight_cast",
            Self::InvalidInFlightCursor => "invalid_in_flight_cursor",
            Self::InvalidInFlightModes => "invalid_in_flight_modes",
            Self::InvalidInFlightSource => "invalid_in_flight_source",
            Self::InvalidInFlightSources => "invalid_in_flight_sources",
            Self::InvalidInFlightTargets => "invalid_in_flight_targets",
            Self::InvalidInFlightVariables => "invalid_in_flight_variables",
            Self::InvalidResolutionEffect => "invalid_resolution_effect",
            Self::InvalidStackRole => "invalid_stack_role",
            Self::LandCountOverflow => "land_count_overflow",
            Self::LifeOverflow => "life_overflow",
            Self::ManaAbilityEffect => "mana_ability_effect",
            Self::ManaAbilityPlayer => "mana_ability_player",
            Self::ManaAbilityProgram => "mana_ability_program",
            Self::ManaAbilityShape => "mana_ability_shape",
            Self::MissingSpellProgram => "missing_spell_program",
            Self::PaymentProjection => "payment_projection",
            Self::ProgramEvaluation => "program_evaluation",
            Self::Proposal => "proposal",
            Self::RevisionOverflow => "revision_overflow",
            Self::SpellCountOverflow => "spell_count_overflow",
            Self::SpellController => "spell_controller",
            Self::SpellDefinition => "spell_definition",
            Self::SpellOwner => "spell_owner",
            Self::StackObject => "stack_object",
            Self::StateBasedIterationOverflow => "state_based_iteration_overflow",
            Self::StepOrdinalOverflow => "step_ordinal_overflow",
            Self::TriggerPlayer => "trigger_player",
            Self::TriggerConditionProgramUnhandled => "trigger_condition_program_unhandled",
            Self::TurnOverflow => "turn_overflow",
            Self::UnsupportedCombatRecipient => "unsupported_combat_recipient",
            Self::UnsupportedManaCost => "unsupported_mana_cost",
            Self::UnsupportedSpellProgram => "unsupported_spell_program",
            Self::UnsupportedTeamTarget => "unsupported_team_target",
            Self::UnsupportedTriggerEffect => "unsupported_trigger_effect",
            Self::UnsupportedTurnBoundary => "unsupported_turn_boundary",
            Self::ZeroStateBasedWorkBudget => "zero_state_based_work_budget",
            Self::ZoneTriggerMissingMetadata => "zone_trigger_missing_metadata",
            Self::ZoneTriggerRegion => "zone_trigger_region",
            Self::ZoneChange => "zone_change",
            Self::Characteristics => "characteristics",
            Self::VariableRangeOverflow => "variable_range_overflow",
        }
    }
}

impl fmt::Display for EngineFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for EngineFault {}
