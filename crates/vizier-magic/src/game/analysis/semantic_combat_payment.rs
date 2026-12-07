#![forbid(clippy::wildcard_enum_match_arm)]
//! Export the payer's uncommitted combat declaration through visible handles.
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::InFlightSubject;
use crate::{MagicCommand, MagicEngine, SemanticCombatDeclaration, SimulationError};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticCombatDeclaration>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref().filter(|cursor| {
        (cursor.subject == InFlightSubject::CombatDeclaration
            || crate::game::combat_attack_payment::is_pending(engine, cursor)
            || crate::game::enlist_attack::is_pending(engine, cursor)
            || crate::game::exert_attack::is_pending(engine, cursor))
            && engine.decision_authority(cursor.decision_player) == Some(context.view.viewer)
    }) else {
        return Ok(None);
    };
    let command = &engine
        .idempotency
        .get(&(cursor.meta.actor, cursor.meta.command_id))
        .ok_or(SimulationError::InvalidObservation)?
        .command;
    let bind = |objects: &[vizier_core::ObjectId]| {
        objects
            .iter()
            .map(|object| context.bound_object(*object))
            .collect::<Result<Vec<_>, _>>()
    };
    Ok(Some(match command {
        MagicCommand::DeclareAttackers {
            attacker_defenders,
            attackers,
            defender,
            bands,
        } => SemanticCombatDeclaration::Attack {
            attacker_defenders: crate::game::analysis::attack_defenders::export(
                context,
                attacker_defenders,
            )?,
            attackers: bind(attackers)?,
            defender: *defender,
            bands: bands
                .iter()
                .map(|band| bind(&band.attackers))
                .collect::<Result<_, _>>()?,
        },
        MagicCommand::DeclareBlockers { blocks } => SemanticCombatDeclaration::Block {
            blocks: blocks
                .iter()
                .map(|block| {
                    Ok((
                        context.bound_object(block.blocker)?,
                        context.bound_object(block.attacker)?,
                    ))
                })
                .collect::<Result<_, SimulationError>>()?,
        },
        MagicCommand::ChooseValue { .. }
        | MagicCommand::ChooseTriggerOrder { .. }
        | MagicCommand::ChooseStartingPlayer { .. }
        | MagicCommand::KeepOpeningHand
        | MagicCommand::Mulligan
        | MagicCommand::Concede
        | MagicCommand::PlayLand { .. }
        | MagicCommand::PlayBackFace { .. }
        | MagicCommand::ActivateManaAbility { .. }
        | MagicCommand::ActivateManaAbilityWithTriggeredMana { .. }
        | MagicCommand::ActivateAbility { .. }
        | MagicCommand::TakeSpecialAction { .. }
        | MagicCommand::CastSpell { .. }
        | MagicCommand::ChooseModes { .. }
        | MagicCommand::ChooseVariables { .. }
        | MagicCommand::ChooseTargets { .. }
        | MagicCommand::ChooseObject { .. }
        | MagicCommand::ChooseTappedState { .. }
        | MagicCommand::ChooseBasicLandType { .. }
        | MagicCommand::ChooseTextWordSubstitution { .. }
        | MagicCommand::ChooseManaAbility { .. }
        | MagicCommand::ChooseDamageInterception { .. }
        | MagicCommand::ChooseReplacement { .. }
        | MagicCommand::ChooseObjectGroup { .. }
        | MagicCommand::ChooseVenture { .. }
        | MagicCommand::ChooseProliferate { .. }
        | MagicCommand::ChooseComponent { .. }
        | MagicCommand::ChooseDiscardPlacement { .. }
        | MagicCommand::DecisionCancellation { .. }
        | MagicCommand::ChoosePayment { .. }
        | MagicCommand::AssignCombatDamage { .. }
        | MagicCommand::PassPriority => return Err(SimulationError::InvalidObservation),
    }))
}
