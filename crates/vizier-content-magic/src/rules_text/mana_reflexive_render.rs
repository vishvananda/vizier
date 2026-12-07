//! The paid instruction and its separately targeted companion retain their own envelopes.
use super::RulesTextRenderer;
use super::fragments::{TokenBuilder, mana_cost_tokens};
use super::token::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, DefinitionCatalog, ResolutionPaymentCost};

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = renderer
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let error = RulesTextErrorKind::InvalidProgramShape("optional mana reflexive ability");
    let trigger = ability.trigger.as_ref().ok_or(error.clone())?;
    let payment = ability.resolution_payment.as_ref().ok_or(error.clone())?;
    let ResolutionPaymentCost::FixedReflexive {
        cost,
        reflexive_ordinal,
    } = payment.cost
    else {
        return Err(error);
    };
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if ability.kind != AbilityKind::Triggered
        || !ability.targets.is_empty()
        || payment.payer != crate::TriggerPlayer::AbilityController
        || payment.effect_on != crate::ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
        || !program.parameters.is_empty()
        || program.operations.as_slice() != [vizier_rules::Operation::Return]
    {
        return Err(error);
    }
    let companion = catalog
        .ability_on_owner(ability.owner, reflexive_ordinal)
        .and_then(|id| catalog.ability(id))
        .ok_or(error.clone())?;
    if companion.kind != AbilityKind::Triggered || companion.resolution_payment.is_some() {
        return Err(error);
    }
    let mut effect = companion.clone();
    effect.kind = AbilityKind::Spell;
    effect.trigger = None;
    let body = if super::artifact_animation_render::mechanic_name(catalog, companion)
        == Some("damage.targeted_numeric")
    {
        super::numeric_render::render_reflexive_damage(catalog, face, &effect)?
    } else {
        let mut body = renderer.render_ability(&effect)?.tokens;
        let Some(RulesTextToken::Text(text)) = body.first_mut() else {
            return Err(error);
        };
        text.get_mut(..1)
            .ok_or(error.clone())?
            .make_ascii_lowercase();
        body
    };
    let mut output = TokenBuilder::default();
    super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        ability,
        trigger,
    )?;
    output.text(", you may pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(". When you do, ");
    output.extend(body);
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(ability.id),
        tokens: output.finish(),
    })
}
