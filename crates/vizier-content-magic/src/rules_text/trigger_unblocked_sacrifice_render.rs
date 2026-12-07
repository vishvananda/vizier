use vizier_rules::{ActionKind, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome, SourceTapCondition, TargetPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
    TriggerSubject, ZoneChangeReasonFilter,
};

use super::super::fragments::{TokenBuilder, object_subject, target_phrase};
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use super::{decoder, trigger};

pub(super) fn render_destroy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    validate_common(ability, &[crate::TriggerCapture::DefendingPlayer])?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("unblocked sacrifice destroy target"));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || target.predicate != TargetPredicate::DefendingPlayerCreature
    {
        return Err(invalid("unblocked sacrifice destroy target"));
    }
    let decoder = decoder(catalog, ability)?;
    let [actual_target, regeneration_allowed] = decoder.action(ActionKind::DestroyObject)? else {
        return Err(invalid("unblocked sacrifice destroy action"));
    };
    let [parameter] = decoder.program.parameters.as_slice() else {
        return Err(invalid("unblocked sacrifice destroy parameter"));
    };
    if parameter.value_type != ValueType::Target
        || actual_target != parameter
        || decoder.boolean(*regeneration_allowed)?
        || decoder.program.kind != ProgramKind::TriggerResolution
    {
        return Err(invalid("unblocked sacrifice destroy operands"));
    }
    decoder.require_validated_target(*actual_target)?;

    let mut output = prefix(catalog, face, "destroy target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(". It can't be regenerated.");
    Ok(output.finish())
}

pub(super) fn render_discard(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    validate_common(ability, &[crate::TriggerCapture::DefendingPlayer])?;
    if !ability.targets.is_empty() {
        return Err(invalid("unblocked sacrifice discard shape"));
    }
    let decoder = decoder(catalog, ability)?;
    let [player] = decoder.program.parameters.as_slice() else {
        return Err(invalid("unblocked sacrifice discard parameter"));
    };
    let [actual_player, chooser, count] = decoder.action(ActionKind::TargetHandDiscardByChooser)?
    else {
        return Err(invalid("unblocked sacrifice discard action"));
    };
    let count = decoder.integer(*count)?;
    if player.value_type != ValueType::Player
        || actual_player != player
        || chooser != player
        || count <= 0
        || decoder.program.kind != ProgramKind::TriggerResolution
    {
        return Err(invalid("unblocked sacrifice discard operands"));
    }
    decoder.require_player_parameter(*player)?;

    let mut output = prefix(catalog, face, "defending player discards ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(count),
        style: NumberStyle::Word,
    }));
    output.text(" cards.");
    Ok(output.finish())
}

fn validate_common(
    ability: &AbilityDefinition,
    captures: &[crate::TriggerCapture],
) -> Result<(), RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::AttackerUnblocked
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Source
        || trigger.captures.as_slice() != captures
        || trigger.observation_condition.is_some()
        || !ability.additional_costs.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid("unblocked sacrifice trigger shape"));
    }
    let sacrifice = ability
        .resolution_sacrifice
        .as_ref()
        .ok_or(invalid("unblocked sacrifice definition"))?;
    if sacrifice.predicate != TargetPredicate::Permanent
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || !sacrifice.source_only
        || sacrifice.minimum != 0
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Sacrificed
    {
        return Err(invalid("unblocked sacrifice choice"));
    }
    Ok(())
}

fn prefix(catalog: &DefinitionCatalog, face: AbilitySource<'_>, effect: &str) -> TokenBuilder {
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(" attacks and isn't blocked, you may sacrifice it. If you do, ");
    output.text(effect);
    output
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
