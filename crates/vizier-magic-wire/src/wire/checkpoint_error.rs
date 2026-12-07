use vizier_protocol::vizier::mtg::private::v2 as private;

use super::WireError;
use crate::{CommandRejection, EngineFault};

pub(super) const fn encode_rejection(value: CommandRejection) -> private::StoredCommandRejection {
    use private::StoredCommandRejection as Wire;
    match value {
        CommandRejection::AttackDeclarationUnavailable => Wire::AttackDeclarationUnavailable,
        CommandRejection::BlockDeclarationUnavailable => Wire::BlockDeclarationUnavailable,
        CommandRejection::CannotCastLand => Wire::CannotCastLand,
        CommandRejection::CastTimingRestriction => Wire::CastTimingRestriction,
        CommandRejection::CannotPay => Wire::CannotPay,
        CommandRejection::CombatDamageAssignmentUnavailable => {
            Wire::CombatDamageAssignmentUnavailable
        }
        CommandRejection::CombatDamageOverflow => Wire::CombatDamageOverflow,
        CommandRejection::CombatDamageTotal => Wire::CombatDamageTotal,
        CommandRejection::CommandIdPayloadMismatch => Wire::CommandIdPayloadMismatch,
        CommandRejection::DecisionPending => Wire::DecisionPending,
        CommandRejection::DuplicateCombatDamageRecipient => Wire::DuplicateCombatDamageRecipient,
        CommandRejection::GameEnded => Wire::GameEnded,
        CommandRejection::IllegalAttacker => Wire::IllegalAttacker,
        CommandRejection::IllegalBlocker => Wire::IllegalBlocker,
        CommandRejection::IllegalCombatDamageAssignment => Wire::IllegalCombatDamageAssignment,
        CommandRejection::IllegalCombatDamageRecipient => Wire::IllegalCombatDamageRecipient,
        CommandRejection::IllegalDamageInterceptionDecision => {
            Wire::IllegalDamageInterceptionDecision
        }
        CommandRejection::IllegalDefender => Wire::IllegalDefender,
        CommandRejection::IllegalModeDecision => Wire::IllegalModeDecision,
        CommandRejection::IllegalManaAbilityDecision => Wire::IllegalManaAbilityDecision,
        CommandRejection::IllegalObjectDecision => Wire::IllegalObjectDecision,
        CommandRejection::IllegalPaymentDecision => Wire::IllegalPaymentDecision,
        CommandRejection::IllegalTargetDecision => Wire::IllegalTargetDecision,
        CommandRejection::IllegalVariableDecision => Wire::IllegalVariableDecision,
        CommandRejection::IncompleteCombatDamageAssignment => {
            Wire::IncompleteCombatDamageAssignment
        }
        CommandRejection::InvalidActor => Wire::InvalidActor,
        CommandRejection::InvalidInFlightCast => Wire::InvalidInFlightCast,
        CommandRejection::LandLimit => Wire::LandLimit,
        CommandRejection::LandTiming => Wire::LandTiming,
        CommandRejection::ManaSourceUnavailable => Wire::ManaSourceUnavailable,
        CommandRejection::NoLegalTargets => Wire::NoLegalTargets,
        CommandRejection::NoPendingCommand => Wire::NoPendingCommand,
        CommandRejection::NoPendingDecision => Wire::NoPendingDecision,
        CommandRejection::NoPriority => Wire::NoPriority,
        CommandRejection::NotCard => Wire::NotCard,
        CommandRejection::NotDefendingPlayer => Wire::NotDefendingPlayer,
        CommandRejection::NotInHand => Wire::NotInHand,
        CommandRejection::NotLand => Wire::NotLand,
        CommandRejection::NotManaLand => Wire::NotManaLand,
        CommandRejection::OpeningHandAlreadyKept => Wire::OpeningHandAlreadyKept,
        CommandRejection::OpeningHandClosed => Wire::OpeningHandClosed,
        CommandRejection::PriorityUnavailable => Wire::PriorityUnavailable,
        CommandRejection::SorceryTiming => Wire::SorceryTiming,
        CommandRejection::StaleRevision => Wire::StaleRevision,
        CommandRejection::TargetContextChanged => Wire::TargetContextChanged,
        CommandRejection::UnknownObject => Wire::UnknownObject,
        CommandRejection::UnknownAbility => Wire::UnknownAbility,
        CommandRejection::UnknownPaymentSource => Wire::UnknownPaymentSource,
        CommandRejection::UnknownPlayer => Wire::UnknownPlayer,
        CommandRejection::WrongMatch => Wire::WrongMatch,
    }
}

pub(super) fn decode_rejection(value: i32) -> Result<CommandRejection, WireError> {
    use private::StoredCommandRejection as Wire;
    Ok(
        match Wire::try_from(value).map_err(|_| {
            WireError::new(
                super::WireErrorKind::InvalidEnum,
                "stored_outcome.rejection",
            )
        })? {
            Wire::Unspecified => {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidEnum,
                    "stored_outcome.rejection",
                ));
            }
            Wire::AttackDeclarationUnavailable => CommandRejection::AttackDeclarationUnavailable,
            Wire::BlockDeclarationUnavailable => CommandRejection::BlockDeclarationUnavailable,
            Wire::CannotCastLand => CommandRejection::CannotCastLand,
            Wire::CastTimingRestriction => CommandRejection::CastTimingRestriction,
            Wire::CannotPay => CommandRejection::CannotPay,
            Wire::CombatDamageAssignmentUnavailable => {
                CommandRejection::CombatDamageAssignmentUnavailable
            }
            Wire::CombatDamageOverflow => CommandRejection::CombatDamageOverflow,
            Wire::CombatDamageTotal => CommandRejection::CombatDamageTotal,
            Wire::CommandIdPayloadMismatch => CommandRejection::CommandIdPayloadMismatch,
            Wire::DecisionPending => CommandRejection::DecisionPending,
            Wire::DuplicateCombatDamageRecipient => {
                CommandRejection::DuplicateCombatDamageRecipient
            }
            Wire::GameEnded => CommandRejection::GameEnded,
            Wire::IllegalAttacker => CommandRejection::IllegalAttacker,
            Wire::IllegalBlocker => CommandRejection::IllegalBlocker,
            Wire::IllegalCombatDamageAssignment => CommandRejection::IllegalCombatDamageAssignment,
            Wire::IllegalCombatDamageRecipient => CommandRejection::IllegalCombatDamageRecipient,
            Wire::IllegalDamageInterceptionDecision => {
                CommandRejection::IllegalDamageInterceptionDecision
            }
            Wire::IllegalDefender => CommandRejection::IllegalDefender,
            Wire::IllegalModeDecision => CommandRejection::IllegalModeDecision,
            Wire::IllegalManaAbilityDecision => CommandRejection::IllegalManaAbilityDecision,
            Wire::IllegalObjectDecision => CommandRejection::IllegalObjectDecision,
            Wire::IllegalPaymentDecision => CommandRejection::IllegalPaymentDecision,
            Wire::IllegalTargetDecision => CommandRejection::IllegalTargetDecision,
            Wire::IllegalVariableDecision => CommandRejection::IllegalVariableDecision,
            Wire::IncompleteCombatDamageAssignment => {
                CommandRejection::IncompleteCombatDamageAssignment
            }
            Wire::InvalidActor => CommandRejection::InvalidActor,
            Wire::InvalidInFlightCast => CommandRejection::InvalidInFlightCast,
            Wire::LandLimit => CommandRejection::LandLimit,
            Wire::LandTiming => CommandRejection::LandTiming,
            Wire::ManaSourceUnavailable => CommandRejection::ManaSourceUnavailable,
            Wire::NoLegalTargets => CommandRejection::NoLegalTargets,
            Wire::NoPendingCommand => CommandRejection::NoPendingCommand,
            Wire::NoPendingDecision => CommandRejection::NoPendingDecision,
            Wire::NoPriority => CommandRejection::NoPriority,
            Wire::NotCard => CommandRejection::NotCard,
            Wire::NotDefendingPlayer => CommandRejection::NotDefendingPlayer,
            Wire::NotInHand => CommandRejection::NotInHand,
            Wire::NotLand => CommandRejection::NotLand,
            Wire::NotManaLand => CommandRejection::NotManaLand,
            Wire::OpeningHandAlreadyKept => CommandRejection::OpeningHandAlreadyKept,
            Wire::OpeningHandClosed => CommandRejection::OpeningHandClosed,
            Wire::PriorityUnavailable => CommandRejection::PriorityUnavailable,
            Wire::SorceryTiming => CommandRejection::SorceryTiming,
            Wire::StaleRevision => CommandRejection::StaleRevision,
            Wire::TargetContextChanged => CommandRejection::TargetContextChanged,
            Wire::UnknownObject => CommandRejection::UnknownObject,
            Wire::UnknownAbility => CommandRejection::UnknownAbility,
            Wire::UnknownPaymentSource => CommandRejection::UnknownPaymentSource,
            Wire::UnknownPlayer => CommandRejection::UnknownPlayer,
            Wire::WrongMatch => CommandRejection::WrongMatch,
        },
    )
}

pub(super) const fn encode_fault(value: EngineFault) -> private::StoredEngineFault {
    use private::StoredEngineFault as Wire;
    match value {
        EngineFault::AbilityDefinition => Wire::AbilityDefinition,
        EngineFault::AbilityProgram => Wire::AbilityProgram,
        EngineFault::Arena => Wire::Arena,
        EngineFault::AttackCountOverflow => Wire::AttackCountOverflow,
        EngineFault::CombatBlocker => Wire::CombatBlocker,
        EngineFault::CombatDamageStep => Wire::CombatDamageStep,
        EngineFault::CombatDamageStepMissing => Wire::CombatDamageStepMissing,
        EngineFault::CombatHasNoDefender => Wire::CombatHasNoDefender,
        EngineFault::CombatMissing => Wire::CombatMissing,
        EngineFault::CombatPower => Wire::CombatPower,
        EngineFault::CombatStage => Wire::CombatStage,
        EngineFault::CombatToughness => Wire::CombatToughness,
        EngineFault::CreatureOwner => Wire::CreatureOwner,
        EngineFault::DecisionIdOverflow => Wire::DecisionIdOverflow,
        EngineFault::DecisionRevisionOverflow => Wire::DecisionRevisionOverflow,
        EngineFault::DecisionRouting => Wire::DecisionRouting,
        EngineFault::DrawCountOverflow => Wire::DrawCountOverflow,
        EngineFault::DrawPlayer => Wire::DrawPlayer,
        EngineFault::EffectIdentity => Wire::EffectIdentity,
        EngineFault::EmptyEventTransaction => Wire::EmptyEventTransaction,
        EngineFault::EmptyStateBasedEvent => Wire::EmptyStateBasedEvent,
        EngineFault::EmptyTriggerEvent => Wire::EmptyTriggerEvent,
        EngineFault::EventApply => Wire::EventApply,
        EngineFault::InFlightFenceMismatch => Wire::InFlightFenceMismatch,
        EngineFault::InFlightResumeHashMismatch => Wire::InFlightResumeHashMismatch,
        EngineFault::InvalidInFlightChoices => Wire::InvalidInFlightChoices,
        EngineFault::InvalidInFlightCast => Wire::InvalidInFlightCast,
        EngineFault::InvalidInFlightCursor => Wire::InvalidInFlightCursor,
        EngineFault::InvalidInFlightModes => Wire::InvalidInFlightModes,
        EngineFault::InvalidInFlightSource => Wire::InvalidInFlightSource,
        EngineFault::InvalidInFlightSources => Wire::InvalidInFlightSources,
        EngineFault::InvalidInFlightTargets => Wire::InvalidInFlightTargets,
        EngineFault::InvalidInFlightVariables => Wire::InvalidInFlightVariables,
        EngineFault::InvalidResolutionEffect => Wire::InvalidResolutionEffect,
        EngineFault::InvalidStackRole => Wire::InvalidStackRole,
        EngineFault::LandCountOverflow => Wire::LandCountOverflow,
        EngineFault::LifeOverflow => Wire::LifeOverflow,
        EngineFault::ManaAbilityEffect => Wire::ManaAbilityEffect,
        EngineFault::ManaAbilityPlayer => Wire::ManaAbilityPlayer,
        EngineFault::ManaAbilityProgram => Wire::ManaAbilityProgram,
        EngineFault::ManaAbilityShape => Wire::ManaAbilityShape,
        EngineFault::MissingSpellProgram => Wire::MissingSpellProgram,
        EngineFault::PaymentProjection => Wire::PaymentProjection,
        EngineFault::ProgramEvaluation => Wire::ProgramEvaluation,
        EngineFault::Proposal => Wire::Proposal,
        EngineFault::RevisionOverflow => Wire::RevisionOverflow,
        EngineFault::SpellCountOverflow => Wire::SpellCountOverflow,
        EngineFault::SpellController => Wire::SpellController,
        EngineFault::SpellDefinition => Wire::SpellDefinition,
        EngineFault::SpellOwner => Wire::SpellOwner,
        EngineFault::StackObject => Wire::StackObject,
        EngineFault::StateBasedIterationOverflow => Wire::StateBasedIterationOverflow,
        EngineFault::StepOrdinalOverflow => Wire::StepOrdinalOverflow,
        EngineFault::TriggerPlayer => Wire::TriggerPlayer,
        EngineFault::TriggerConditionProgramUnhandled => Wire::TriggerConditionProgramUnhandled,
        EngineFault::TurnOverflow => Wire::TurnOverflow,
        EngineFault::UnsupportedCombatRecipient => Wire::UnsupportedCombatRecipient,
        EngineFault::UnsupportedManaCost => Wire::UnsupportedManaCost,
        EngineFault::UnsupportedSpellProgram => Wire::UnsupportedSpellProgram,
        EngineFault::UnsupportedTeamTarget => Wire::UnsupportedTeamTarget,
        EngineFault::UnsupportedTriggerEffect => Wire::UnsupportedTriggerEffect,
        EngineFault::UnsupportedTurnBoundary => Wire::UnsupportedTurnBoundary,
        EngineFault::ZeroStateBasedWorkBudget => Wire::ZeroStateBasedWorkBudget,
        EngineFault::ZoneTriggerMissingMetadata => Wire::ZoneTriggerMissingMetadata,
        EngineFault::ZoneTriggerRegion => Wire::ZoneTriggerRegion,
        EngineFault::ZoneChange => Wire::ZoneChange,
        EngineFault::Characteristics => Wire::Characteristics,
        EngineFault::VariableRangeOverflow => Wire::VariableRangeOverflow,
    }
}

pub(super) fn decode_fault(value: i32) -> Result<EngineFault, WireError> {
    use private::StoredEngineFault as Wire;
    Ok(
        match Wire::try_from(value).map_err(|_| {
            WireError::new(super::WireErrorKind::InvalidEnum, "stored_outcome.fault")
        })? {
            Wire::Unspecified => {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidEnum,
                    "stored_outcome.fault",
                ));
            }
            Wire::AbilityDefinition => EngineFault::AbilityDefinition,
            Wire::AbilityProgram => EngineFault::AbilityProgram,
            Wire::Arena => EngineFault::Arena,
            Wire::AttackCountOverflow => EngineFault::AttackCountOverflow,
            Wire::CombatBlocker => EngineFault::CombatBlocker,
            Wire::CombatDamageStep => EngineFault::CombatDamageStep,
            Wire::CombatDamageStepMissing => EngineFault::CombatDamageStepMissing,
            Wire::CombatHasNoDefender => EngineFault::CombatHasNoDefender,
            Wire::CombatMissing => EngineFault::CombatMissing,
            Wire::CombatPower => EngineFault::CombatPower,
            Wire::CombatStage => EngineFault::CombatStage,
            Wire::CombatToughness => EngineFault::CombatToughness,
            Wire::CreatureOwner => EngineFault::CreatureOwner,
            Wire::DecisionIdOverflow => EngineFault::DecisionIdOverflow,
            Wire::DecisionRevisionOverflow => EngineFault::DecisionRevisionOverflow,
            Wire::DecisionRouting => EngineFault::DecisionRouting,
            Wire::DrawCountOverflow => EngineFault::DrawCountOverflow,
            Wire::DrawPlayer => EngineFault::DrawPlayer,
            Wire::EffectIdentity => EngineFault::EffectIdentity,
            Wire::EmptyEventTransaction => EngineFault::EmptyEventTransaction,
            Wire::EmptyStateBasedEvent => EngineFault::EmptyStateBasedEvent,
            Wire::EmptyTriggerEvent => EngineFault::EmptyTriggerEvent,
            Wire::EventApply => EngineFault::EventApply,
            Wire::InFlightFenceMismatch => EngineFault::InFlightFenceMismatch,
            Wire::InFlightResumeHashMismatch => EngineFault::InFlightResumeHashMismatch,
            Wire::InvalidInFlightChoices => EngineFault::InvalidInFlightChoices,
            Wire::InvalidInFlightCast => EngineFault::InvalidInFlightCast,
            Wire::InvalidInFlightCursor => EngineFault::InvalidInFlightCursor,
            Wire::InvalidInFlightModes => EngineFault::InvalidInFlightModes,
            Wire::InvalidInFlightSource => EngineFault::InvalidInFlightSource,
            Wire::InvalidInFlightSources => EngineFault::InvalidInFlightSources,
            Wire::InvalidInFlightTargets => EngineFault::InvalidInFlightTargets,
            Wire::InvalidInFlightVariables => EngineFault::InvalidInFlightVariables,
            Wire::InvalidResolutionEffect => EngineFault::InvalidResolutionEffect,
            Wire::InvalidStackRole => EngineFault::InvalidStackRole,
            Wire::LandCountOverflow => EngineFault::LandCountOverflow,
            Wire::LifeOverflow => EngineFault::LifeOverflow,
            Wire::ManaAbilityEffect => EngineFault::ManaAbilityEffect,
            Wire::ManaAbilityPlayer => EngineFault::ManaAbilityPlayer,
            Wire::ManaAbilityProgram => EngineFault::ManaAbilityProgram,
            Wire::ManaAbilityShape => EngineFault::ManaAbilityShape,
            Wire::MissingSpellProgram => EngineFault::MissingSpellProgram,
            Wire::PaymentProjection => EngineFault::PaymentProjection,
            Wire::ProgramEvaluation => EngineFault::ProgramEvaluation,
            Wire::Proposal => EngineFault::Proposal,
            Wire::RevisionOverflow => EngineFault::RevisionOverflow,
            Wire::SpellCountOverflow => EngineFault::SpellCountOverflow,
            Wire::SpellController => EngineFault::SpellController,
            Wire::SpellDefinition => EngineFault::SpellDefinition,
            Wire::SpellOwner => EngineFault::SpellOwner,
            Wire::StackObject => EngineFault::StackObject,
            Wire::StateBasedIterationOverflow => EngineFault::StateBasedIterationOverflow,
            Wire::StepOrdinalOverflow => EngineFault::StepOrdinalOverflow,
            Wire::TriggerPlayer => EngineFault::TriggerPlayer,
            Wire::TriggerConditionProgramUnhandled => EngineFault::TriggerConditionProgramUnhandled,
            Wire::TurnOverflow => EngineFault::TurnOverflow,
            Wire::UnsupportedCombatRecipient => EngineFault::UnsupportedCombatRecipient,
            Wire::UnsupportedManaCost => EngineFault::UnsupportedManaCost,
            Wire::UnsupportedSpellProgram => EngineFault::UnsupportedSpellProgram,
            Wire::UnsupportedTeamTarget => EngineFault::UnsupportedTeamTarget,
            Wire::UnsupportedTriggerEffect => EngineFault::UnsupportedTriggerEffect,
            Wire::UnsupportedTurnBoundary => EngineFault::UnsupportedTurnBoundary,
            Wire::ZeroStateBasedWorkBudget => EngineFault::ZeroStateBasedWorkBudget,
            Wire::ZoneTriggerMissingMetadata => EngineFault::ZoneTriggerMissingMetadata,
            Wire::ZoneTriggerRegion => EngineFault::ZoneTriggerRegion,
            Wire::ZoneChange => EngineFault::ZoneChange,
            Wire::Characteristics => EngineFault::Characteristics,
            Wire::VariableRangeOverflow => EngineFault::VariableRangeOverflow,
        },
    )
}
