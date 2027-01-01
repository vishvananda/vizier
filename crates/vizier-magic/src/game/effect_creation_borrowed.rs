//! Rule 611.2c. Each affected permanent gets the donor’s activated
//! abilities as they exist at resolution. Only the ability definitions,
//! recipient and any payment permission survive in the layer parts.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    Color, ContinuousEffectContext, ContinuousEffectMutation, EffectId, EffectKind, EffectState,
    EngineFault, MagicEventKind, RulesQuery, RulesSource, TypedValue, append_continuous_parts,
    captured_object,
};
use crate::game::{activation_announcement, command};

pub(super) fn mutation(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    request: &ContinuousEffectMutation<'_>,
    donor_capture: u16,
    spend_color: Option<u8>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let Some(donor) = captured_object(engine, request.captures, donor_capture)? else {
        return Ok(None);
    };
    let recipient = request.target.ok_or(EngineFault::Characteristics)?;
    let origin = RulesSource::Object(context.source_object.clone());
    let cause = crate::state::CauseRef::Rule(crate::state::RuleTag(608));
    let abilities =
        engine.with_staged_changes(&origin, cause, request.prior_mutations, |query| {
            let current = query
                .current_characteristics_shared(donor)
                .map_err(|_| EngineFault::Characteristics)?;
            crate::state::characteristics::snapshot_activated_abilities(
                query.pack.catalog(),
                &current,
            )
            .map_err(|_| EngineFault::Characteristics)
        })?;
    let color = spend_color
        .map(|printed| {
            let mask = context
                .color_words
                .map_or(printed, vizier_content_magic::ColorSet::bits);
            activation_announcement::resolved_colors(mask)
                .next()
                .ok_or(EngineFault::Characteristics)
        })
        .transpose()?;
    let mut combined: Option<Box<EffectState>> = None;
    for definition in abilities {
        let Some(MagicEventKind::EffectCreated(mut grant)) =
            engine.grant_ability_effect(effect_id, context, recipient, definition, false, true)?
        else {
            return Err(EngineFault::Characteristics);
        };
        // Keep the verified contribution as the public producer. Admission
        // can check the payment scope without finding the donor again.
        grant.program = request.contribution;
        mark_instance(&mut grant, color)?;
        if let Some(effect) = &mut combined {
            append_continuous_parts(effect, *grant)?;
        } else {
            combined = Some(grant);
        }
    }
    Ok(combined.map(MagicEventKind::EffectCreated))
}

fn mark_instance(effect: &mut EffectState, color: Option<Color>) -> Result<(), EngineFault> {
    let EffectKind::Continuous(continuous) = &mut effect.kind else {
        return Err(EngineFault::Characteristics);
    };
    let [part] = continuous.parts.as_mut_slice() else {
        return Err(EngineFault::Characteristics);
    };
    if let Some(color) = color {
        part.operation = command::GRANT_WITH_SPENDING_EFFECT;
        effect.captured.push(TypedValue::Color(color));
        part.capture_range.end =
            u16::try_from(effect.captured.len()).map_err(|_| EngineFault::Characteristics)?;
    } else {
        part.operation = command::BORROWED_ACTIVATION_EFFECT;
    }
    Ok(())
}

/// The public record is a snapshot. Re-reading the donor would both
/// lose grants on departure and admit abilities gained after resolution.
pub(in crate::game) fn valid(
    catalog: &vizier_content_magic::DefinitionCatalog,
    effect: &EffectState,
) -> bool {
    use crate::state::{AffectedSetPolicy, ContinuousLayer, Duration};
    use vizier_content_magic::{AbilityKind, StaticOperation, decode_static_operation};

    let EffectKind::Continuous(continuous) = &effect.kind else {
        return true;
    };
    if !continuous.parts.iter().any(|part| {
        matches!(
            part.operation,
            command::GRANT_WITH_SPENDING_EFFECT | command::BORROWED_ACTIVATION_EFFECT
        )
    }) {
        return true;
    }
    let Some(program) = catalog.program(effect.program) else {
        return false;
    };
    let Ok(StaticOperation::GrantActivatedAbilitiesFromPermanent { spend_color, .. }) =
        decode_static_operation(program)
    else {
        return false;
    };
    let AffectedSetPolicy::Locked(affected) = &continuous.affected else {
        return false;
    };
    let [recipient] = affected.as_slice() else {
        return false;
    };
    if effect.controller.is_none()
        || !matches!(effect.duration, Duration::UntilEndOfTurn(_))
        || !continuous.duration_conditions.is_empty()
    {
        return false;
    }
    let expected = if spend_color.is_some() {
        command::GRANT_WITH_SPENDING_EFFECT
    } else {
        command::BORROWED_ACTIVATION_EFFECT
    };
    let mut end = 0;
    for part in &continuous.parts {
        if part.operation != expected
            || part.layer != ContinuousLayer::Ability
            || part.timestamp != effect.created_at
            || part.capture_range.start != end
        {
            return false;
        }
        end = part.capture_range.end;
        let Some(
            [
                TypedValue::Object(target),
                TypedValue::AbilityDefinition(id),
                permission @ ..,
            ],
        ) = part.captures(&effect.captured)
        else {
            return false;
        };
        if target != recipient
            || !matches!(
                (spend_color, permission),
                (None, []) | (Some(_), [TypedValue::Color(_)])
            )
            || !catalog
                .ability(*id)
                .is_some_and(|ability| ability.kind == AbilityKind::Activated)
        {
            return false;
        }
    }
    usize::from(end) == effect.captured.len()
}
