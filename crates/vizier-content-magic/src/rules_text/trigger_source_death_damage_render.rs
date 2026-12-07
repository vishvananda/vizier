use vizier_rules::ProposalKind;

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or(invalid("death trigger"))?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid("source death damage trigger"));
    }
    let decoder = ProgramDecoder::new(
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .ok_or(invalid("death damage resolution program"))?,
    )?;
    let [recipient, amount] = decoder.proposal(ProposalKind::Damage)? else {
        return Err(invalid("death damage proposal"));
    };
    let recipient_text = match ability.targets.as_slice() {
        [] => {
            decoder.require_player_parameter(*recipient)?;
            "you"
        }
        [target]
            if target.predicate == TargetPredicate::Any
                && target.minimum == 1
                && target.maximum == 1
                && target.distinct =>
        {
            decoder.require_validated_target(*recipient)?;
            "any target"
        }
        _ => return Err(invalid("death damage recipient")),
    };
    let NumberExpr::Constant(amount) = decoder.number(*amount)? else {
        return Err(invalid("fixed death damage"));
    };
    if amount <= 0 {
        return Err(invalid("fixed positive death damage"));
    }
    let mut output = TokenBuilder::default();
    output.text("When this creature dies, it deals ");
    output.token(super::fragments::number(amount, NumberStyle::Digits));
    output.text(" damage to ");
    output.text(recipient_text);
    output.text(".");
    Ok(output.finish())
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}

/// Embedded token abilities have no Oracle mechanic sidecar; decode their typed trigger.
pub(in crate::rules_text) fn embedded_token(
    catalog: &DefinitionCatalog,
    renderer: &super::RulesTextRenderer<'_>,
    ability: &AbilityDefinition,
) -> Option<super::RulesTextBlock> {
    if !matches!(ability.owner, crate::AbilityOwner::Token(_)) || ability.trigger.is_none() {
        return None;
    }
    let face = renderer.ability_source(ability.owner)?;
    let mut tokens = render(catalog, face, ability).ok()?;
    for token in &mut tokens {
        if let RulesTextToken::Text(text) = token {
            *text = text.replace("this creature", "this token");
        }
    }
    Some(super::RulesTextBlock {
        source: super::RulesTextBlockSource::Ability(ability.id),
        tokens,
    })
}
