#![forbid(clippy::wildcard_enum_match_arm)]
#[path = "checkpoint_cast_trigger.rs"]
pub(super) mod cast_trigger;

#[path = "checkpoint_attack_trigger.rs"]
pub(super) mod attack_trigger;
#[path = "checkpoint_land_trigger.rs"]
pub(super) mod land_trigger;

use crate::{
    InFlightAction, InFlightSubject, MagicCommand, MagicOutcome, StoredOutcome,
    state::{CommittedBatch, MagicEventKind, PlayerParticipation},
};

pub(super) fn payment_subject(subject: InFlightSubject) -> Option<crate::PaymentSubject> {
    use crate::PaymentSubject;
    match subject {
        InFlightSubject::Cast(object)
        | InFlightSubject::CastBack(object)
        | InFlightSubject::ResolutionSpell(object) => Some(PaymentSubject::Spell(object)),
        InFlightSubject::ActivatedAbility(activation) => {
            Some(PaymentSubject::ActivatedAbility(activation))
        }
        InFlightSubject::ResolutionAbility(object) => {
            Some(PaymentSubject::ResolutionAbility(object))
        }
        InFlightSubject::SpecialAction(effect) => Some(PaymentSubject::SpecialAction(effect)),
        InFlightSubject::CombatDeclaration => Some(PaymentSubject::CombatDeclaration),
        InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => None,
    }
}

pub(super) fn is_suspended_outcome(outcome: &MagicOutcome) -> bool {
    matches!(
        outcome,
        MagicOutcome::SuspendedModes(_)
            | MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::SuspendedVariables(_)
            | MagicOutcome::Suspended(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedPayment(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedObjectGroup(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::SuspendedTextWord(_)
    )
}

pub(super) fn in_flight_command_matches(
    in_flight: &InFlightAction,
    stored: &StoredOutcome,
) -> bool {
    stored.meta == in_flight.meta
        && match (in_flight.subject, &stored.command) {
            (InFlightSubject::TurnBoundary, MagicCommand::ActivateManaAbility { activation }) => {
                in_flight.boundary_damage.as_ref().is_some_and(|progress| {
                    matches!(progress.resume, crate::BoundaryDamageResume::Command)
                        && progress.activations.as_slice() == [*activation]
                })
            }
            (InFlightSubject::Cast(expected), MagicCommand::CastSpell { object })
            | (InFlightSubject::CastBack(expected), MagicCommand::PlayBackFace { object }) => {
                *object == expected
            }
            (InFlightSubject::PlayLand(expected), MagicCommand::PlayLand { object }) => {
                *object == expected && in_flight.cast_face.is_none()
            }
            (InFlightSubject::PlayLand(expected), MagicCommand::PlayBackFace { object }) => {
                *object == expected && in_flight.cast_face.is_some()
            }
            // A play instructed during resolution continues the priority pass.
            // The restored engine also proves that its live instruction
            // authorizes this exact card.
            (
                InFlightSubject::Cast(expected) | InFlightSubject::PlayLand(expected),
                MagicCommand::PassPriority,
            ) => {
                stored.resumes.iter().any(|resume| {
                    matches!(resume.command, MagicCommand::ChooseObject { object, .. } if object == expected)
                })
            }
            (
                InFlightSubject::ActivatedAbility(expected),
                MagicCommand::ActivateAbility { activation },
            ) => *activation == expected,
            (
                InFlightSubject::ActivatedAbility(expected),
                MagicCommand::ActivateManaAbility { activation },
            ) => mana_payment_command_matches(in_flight, expected, *activation, None),
            (
                InFlightSubject::ActivatedAbility(expected),
                MagicCommand::ActivateManaAbilityWithTriggeredMana {
                    activation,
                    accepted,
                },
            ) => mana_payment_command_matches(in_flight, expected, *activation, Some(accepted)),
            (InFlightSubject::TriggerPlacement(_), _)
            | (
                InFlightSubject::OpeningHand,
                MagicCommand::KeepOpeningHand | MagicCommand::Mulligan,
            )
            | (
                InFlightSubject::ResolutionAbility(_)
                | InFlightSubject::ResolutionSpell(_)
                | InFlightSubject::TurnUntap(_)
                | InFlightSubject::CombatDamage
                | InFlightSubject::TurnBoundary
                | InFlightSubject::SpecialAction(_),
                MagicCommand::PassPriority,
            )
            | (InFlightSubject::CombatDamageAssignment, MagicCommand::AssignCombatDamage { .. }) => {
                true
            }
            (
                InFlightSubject::SpecialAction(expected),
                MagicCommand::TakeSpecialAction { effect },
            ) => *effect == expected,
            // An attack declaration that owes a sacrifice as attackers are
            // declared keeps its own command open while the attacking player
            // chooses what to sacrifice.
            (InFlightSubject::TurnBoundary, MagicCommand::DeclareAttackers { .. }) => matches!(
                in_flight.stage,
                crate::InFlightStage::ObjectGroupChoice {
                    kind: crate::ObjectGroupChoiceKind::SacrificePermanents
                        | crate::ObjectGroupChoiceKind::CostPayment,
                    ..
                }
            ),
            // A declaration that costs mana keeps its own command open while
            // its player pays.
            (
                InFlightSubject::CombatDeclaration,
                MagicCommand::DeclareAttackers { .. } | MagicCommand::DeclareBlockers { .. },
            ) => matches!(in_flight.stage, crate::InFlightStage::Payment(_)),
            _ => false,
        }
}

fn mana_payment_command_matches(
    in_flight: &InFlightAction,
    subject: crate::AbilityActivation,
    activation: crate::ManaAbilityActivation,
    accepted: Option<&[vizier_magic::TriggeredManaSelection]>,
) -> bool {
    subject.source == activation.source
        && subject.ability_ordinal == activation.ability_ordinal
        && in_flight.mana_ability.as_deref().is_some_and(|pending| {
            pending.activation == activation && pending.triggered_mana.as_deref() == accepted
        })
}

fn post_boundary_command_matches(in_flight: &InFlightAction, stored: &StoredOutcome) -> bool {
    // Rule 704.5j opens its survivor choice from whatever command produced the
    // duplicate legendary permanents, so it constrains the stage instead.
    let state_based_object_choice = matches!(in_flight.subject, InFlightSubject::TurnBoundary)
        && matches!(in_flight.stage, crate::InFlightStage::ObjectChoice { .. });
    let refreshed_spell_choice = matches!(stored.command, MagicCommand::Concede)
        && matches!(in_flight.subject, InFlightSubject::ResolutionSpell(_))
        && matches!(
            in_flight.stage,
            crate::InFlightStage::ObjectGroupChoice { .. }
                | crate::InFlightStage::DiscardPlacementChoice { .. }
                | crate::InFlightStage::DamageOrder { .. }
        );
    stored.meta.match_id == in_flight.meta.match_id
        && stored.meta.command_id == in_flight.meta.command_id
        && stored.meta.actor == in_flight.meta.actor
        && stored.meta.player == in_flight.meta.player
        && stored.meta.origin == in_flight.meta.origin
        && (state_based_object_choice
            || refreshed_spell_choice
            || cast_trigger::pending_targets(in_flight.subject, &in_flight.stage, &stored.command)
            || attack_trigger::pending_targets(
                in_flight.subject,
                &in_flight.stage,
                &stored.command,
            )
            || land_trigger::pending_targets(in_flight.subject, &in_flight.stage, &stored.command)
            || matches!(
                (in_flight.subject, &stored.command),
                (InFlightSubject::TriggerPlacement(_), _)
                    | (InFlightSubject::ResolutionAbility(_), MagicCommand::Concede)
                    | (
                        InFlightSubject::ResolutionAbility(_)
                            | InFlightSubject::ResolutionSpell(_)
                            | InFlightSubject::TurnUntap(_)
                            | InFlightSubject::CombatDamage
                            | InFlightSubject::TurnBoundary
                            | InFlightSubject::SpecialAction(_),
                        MagicCommand::PassPriority,
                    )
                    | (
                        InFlightSubject::CombatDamageAssignment,
                        MagicCommand::AssignCombatDamage { .. },
                    )
                    | (
                        InFlightSubject::OpeningHand,
                        MagicCommand::KeepOpeningHand
                            | MagicCommand::Mulligan
                            | MagicCommand::Concede,
                    )
            ))
}

pub(super) fn post_boundary_outcome_matches(
    in_flight: &InFlightAction,
    stored: &StoredOutcome,
    batches: &[CommittedBatch],
) -> bool {
    post_boundary_origin_matches(in_flight, stored, batches)
        && matches!(&stored.outcome, MagicOutcome::Committed(batch)
            if batches.last() == Some(batch)
                && batch.revision.0.checked_add(1).map(vizier_core::StateRevision)
                    == Some(in_flight.decision_revision))
}

pub(super) fn post_boundary_origin_matches(
    in_flight: &InFlightAction,
    stored: &StoredOutcome,
    batches: &[CommittedBatch],
) -> bool {
    post_boundary_command_matches(in_flight, stored)
        && batches.last().is_some_and(|batch| {
            batch.command == in_flight.meta.command_id
                && (batch.actor == stored.meta.actor
                    || stored.resumes.iter().any(|resume| {
                        resume.meta.actor == batch.actor
                            && resume.meta.base_revision == batch.base_revision
                    }))
                // A transaction whose first decision was answered before it
                // committed opens its first batch under the answering actor.
                // Accept only actor/revision pairs the engine recorded.
                && batches
                    .iter()
                    .find(|candidate| {
                        candidate.command == batch.command
                            && (candidate.actor == stored.meta.actor
                                || stored
                                    .resumes
                                    .iter()
                                    .any(|resume| resume.meta.actor == candidate.actor))
                    })
                    .is_some_and(|first| {
                        (first.actor == stored.meta.actor
                            && first.base_revision == stored.meta.base_revision)
                            || stored.resumes.iter().any(|resume| {
                                resume.meta.actor == first.actor
                                    && resume.meta.base_revision == first.base_revision
                            })
                    })
                && batch.revision == in_flight.meta.base_revision
                && (!matches!(
                    (in_flight.subject, &stored.command),
                    (InFlightSubject::ResolutionSpell(_), MagicCommand::Concede)
                ) || batch.events.iter().any(|event| {
                    matches!(
                        &event.kind,
                        MagicEventKind::ParticipationChanged {
                            player,
                            before: PlayerParticipation::Playing,
                            after: PlayerParticipation::Conceded { .. },
                            ..
                        } if *player == stored.meta.player
                    )
                }))
        })
}
