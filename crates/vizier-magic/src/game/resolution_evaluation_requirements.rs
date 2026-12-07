//! Invocation requirements for verified programs routed through the evaluator.

use vizier_rules::{
    ActionInvocation, ActionKind, Program, ProgramAction, ProgramInvocations,
    RandomHandProcedureKind, ResourceSequenceMode, inspect_invocations,
};

pub(super) const fn uses_evaluator(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::StartCalledCoinSeries
            | ActionKind::SampleUncalledCoinsPerObject
            | ActionKind::ObjectSelection
            | ActionKind::BindLibrarySelection
            | ActionKind::ConductVote
            | ActionKind::Awaken
            | ActionKind::LearnLesson
            | ActionKind::CipherEncode
            | ActionKind::Clash
            | ActionKind::PublicLibraryPileChoice
            | ActionKind::AdjustExistingCounters
            | ActionKind::BoundedPlayerDraws
            | ActionKind::SimultaneousSacrifice
            | ActionKind::AttackingTokenBatchWithDelayedSacrifice
            | ActionKind::CreationBatchWithDelayedEffect
            | ActionKind::OfferAttackingCopiesForOtherOpponents
            | ActionKind::DistributeCountersAtResolution
            | ActionKind::Discover
            | ActionKind::EnergyCast
            | ActionKind::WaterbendOrDiscard
            | ActionKind::PerformBlight
            | ActionKind::PutTappedAttacking
            | ActionKind::SearchBasicLandToBattlefield
            | ActionKind::RegionCardSelection
            | ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient
            | ActionKind::Populate
            | ActionKind::Proliferate
            | ActionKind::CardCopyCast
            | ActionKind::RevealedDraw
            | ActionKind::PayResourceOrLoseLife
            | ActionKind::VentureIntoDungeon
            | ActionKind::VentureIntoUndercity
            | ActionKind::RevealCreatureWithCountersAndHexproof
            | ActionKind::Explore
            | ActionKind::Connive
            | ActionKind::SubsetPhaseOut
            | ActionKind::PhaseOutControlledPermanents
            | ActionKind::ReturnTargetAndOwnedAurasToOwnersHands
            | ActionKind::AuraReturn
            | ActionKind::DrawRevealDiscardUnlessCardTypes
            | ActionKind::Recruit
            | ActionKind::DrawThenDiscardChosen
            | ActionKind::LibraryTopChoiceAfterDraw
            | ActionKind::DiscardChosen
            | ActionKind::RandomHandProcedure
            | ActionKind::CreateChosenSourceDamagePrevention
            | ActionKind::ShieldObjectFromChosenSource
            | ActionKind::SpecialDamagePrevention
            | ActionKind::CreateChosenSourceDamageRedirection
            | ActionKind::PreventChosenSourceDamageToTarget
            | ActionKind::CreateChosenSourceDamageReflection
            | ActionKind::CreateUnblockedCombatDamagePrevention
    )
}

/// A draw can retain its instruction cursor when all surrounding actions have
/// a planner here. Procedures with their own decisions enter through their
/// existing owner, which resumes their draw tail after that decision.
pub(super) fn admits_draw(program: &Program) -> bool {
    program
        .required_capabilities
        .contains(&vizier_rules::Capability::DrawProposal)
        && inspect_invocations(program).actions.iter().all(|action| {
            action
                .kind
                .invocation_suspension(action.integer_inputs.len())
                == vizier_rules::ActionSuspension::Never
                || uses_evaluator(action.kind)
        })
}

pub(super) fn requires_evaluator(invocations: &ProgramInvocations) -> bool {
    invocations.chooses
        || invocations.actions.iter().any(|action| {
            if action.kind == ActionKind::RandomHandProcedure {
                // A routing capability also includes noninteractive modes. Unknown
                // operands require a choice-capable invocation; only a known typed
                // noninteractive mode may use the separate staging owner.
                action
                    .integer_inputs
                    .get(1)
                    .copied()
                    .flatten()
                    .and_then(RandomHandProcedureKind::from_operand)
                    .is_none_or(RandomHandProcedureKind::requires_player_choice)
            } else if action.kind == ActionKind::Cloak {
                action
                    .integer_inputs
                    .get(2)
                    .copied()
                    .flatten()
                    .and_then(vizier_rules::CloakProcedure::from_tag)
                    .is_none_or(|mode| mode == vizier_rules::CloakProcedure::DisguiseSubset)
            } else if action.kind == ActionKind::EachPlayerResourceSequence {
                resource_mode(action)
                    == Some(ResourceSequenceMode::CoordinatedTapAndLandDestruction)
            } else if action.kind == ActionKind::ExileTopForPlay {
                action
                    .kind
                    .invocation_suspension(action.integer_inputs.len())
                    == vizier_rules::ActionSuspension::TypedContinuation
            } else if action.kind == ActionKind::DiscardHand {
                // The optional integer operand requires receipt-aware staging.
                !action.integer_inputs.is_empty()
            } else if action.kind == ActionKind::MoveHandsToLibraries {
                hand_transfer_mode(action)
                    == Some(vizier_rules::HandLibraryTransfer::HandWithRestock)
            } else {
                uses_evaluator(action.kind)
            }
        })
}

pub(super) fn hand_transfer_mode(
    action: &ActionInvocation,
) -> Option<vizier_rules::HandLibraryTransfer> {
    let mode = action.integer_inputs.get(1).copied().flatten()?;
    vizier_rules::HandLibraryTransfer::from_operand(mode)
}

pub(super) fn resource_mode(action: &ActionInvocation) -> Option<ResourceSequenceMode> {
    let mode = action.integer_inputs.get(1).copied().flatten()?;
    ResourceSequenceMode::from_tag(u8::try_from(mode).ok()?)
}

pub(super) fn has_coordinated_sequence(program: &Program) -> bool {
    program
        .required_capabilities
        .contains(&vizier_rules::Capability::CoreAction(
            ActionKind::EachPlayerResourceSequence,
        ))
        && inspect_invocations(program).actions.iter().any(|action| {
            action.kind == ActionKind::EachPlayerResourceSequence
                && resource_mode(action)
                    == Some(ResourceSequenceMode::CoordinatedTapAndLandDestruction)
        })
}

/// Stage each player proposal before evaluating the following operands.
pub(super) fn has_ordered_player_proposals(program: &Program) -> bool {
    use vizier_rules::{Operation, ProposalKind};

    let mut proposals = 0;
    for operation in &program.operations {
        match operation {
            Operation::ProposeEvent {
                kind: ProposalKind::Draw | ProposalKind::LifeChange,
                ..
            } => proposals += 1,
            Operation::Return => {}
            operation if super::read_only_operation(operation) => {}
            _ => return false,
        }
    }
    proposals >= 2
}
