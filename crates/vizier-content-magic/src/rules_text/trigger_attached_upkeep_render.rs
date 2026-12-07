use vizier_rules::{ActionKind, Operation, ProgramKind, ProposalKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, NumberExpr,
    ResolutionPaymentCost, ResolutionPaymentOutcome, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome, TargetPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerPlayer, TriggerStep,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, attached_target_card_type, effect_recipient, mana_cost_tokens, object_subject,
};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use super::trigger_render::number;

/// Renders "At the beginning of the upkeep of enchanted creature's controller,
/// that player may pay <cost>. If they don't, <source> deals <amount> damage to
/// that player and you tap that creature."
pub(super) fn render_upkeep_attached_controller_damage_and_tap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("upkeep trigger"))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::Any
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-controller upkeep trigger",
        ));
    }
    let payment = ability
        .resolution_payment
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("upkeep payment"))?;
    let ResolutionPaymentCost::Fixed(cost) = &payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape("fixed upkeep cost"));
    };
    if payment.effect_on != ResolutionPaymentOutcome::Declined {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unpaid upkeep consequence",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("upkeep resolution"))?;
    let amount = attached_controller_damage_amount(program)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of the upkeep of ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text("'s controller, that player may pay ");
    output.extend(mana_cost_tokens(catalog, *cost)?);
    output.text(". If they don't, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.token(number(NumberExpr::Constant(amount)));
    output.text(" damage to that player and you tap that ");
    output.token(RulesTextToken::CardType(
        attached_target_card_type(catalog, face)?,
        TermCase::Lowercase,
    ));
    output.text(".");
    Ok(output.finish())
}

/// Renders the Aura form that lets the enchanted artifact's controller
/// sacrifice that artifact to avoid the attached Aura's damage.
pub(super) fn render_upkeep_attached_controller_may_sacrifice_artifact_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("upkeep trigger"))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::Any
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-controller upkeep trigger",
        ));
    }
    let sacrifice =
        ability
            .resolution_sacrifice
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "artifact sacrifice",
            ))?;
    let artifact = catalog.registries.card_types.id_for("Artifact").ok_or(
        RulesTextErrorKind::InvalidProgramShape("artifact card type"),
    )?;
    if sacrifice.predicate != TargetPredicate::PermanentTypes(vec![artifact])
        || sacrifice.controller != TriggerPlayer::ActivePlayer
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || trigger.subject != crate::TriggerSubject::AttachedObject
        || sacrifice.minimum != 0
        || sacrifice.effect_on != ResolutionSacrificeOutcome::DeclinedOrUnavailable
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "bound optional artifact sacrifice",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("upkeep resolution"))?;
    let [player, attached_object] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep damage parameter",
        ));
    };
    if program.kind != ProgramKind::TriggerResolution
        || player.value_type != ValueType::Player
        || attached_object.value_type != ValueType::Object
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed upkeep damage parameter",
        ));
    }
    let decoder = ProgramDecoder::new(program)?;
    let [damage_player, amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep damage proposal",
        ));
    };
    if *damage_player != *player {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "upkeep damage player",
        ));
    }
    let amount = decoder.integer(*amount)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of the upkeep of ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text("'s controller, this Aura deals ");
    output.token(number(NumberExpr::Constant(amount)));
    output.text(" damage to that player unless they sacrifice that ");
    output.token(RulesTextToken::CardType(artifact, TermCase::Lowercase));
    output.text(".");
    Ok(output.finish())
}

/// Reads the damage the unpaid branch deals, after confirming it also taps the
/// attached permanent.
pub(super) fn attached_controller_damage_amount(
    program: &vizier_rules::Program,
) -> Result<i64, RulesTextErrorKind> {
    if !program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                ..
            }
        )
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached permanent tap",
        ));
    }
    let decoder = ProgramDecoder::new(program)?;
    let damage = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } => inputs.get(1).copied(),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached-controller damage",
        ))?;
    decoder.integer(damage)
}
