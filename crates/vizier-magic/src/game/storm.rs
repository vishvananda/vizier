//! Cast-time history belongs to trigger observation, not copy resolution.
use super::{EngineFault, query::RulesQuery};
use crate::state::{ObjectReference, TypedValue};
pub(super) fn cast_captures(
    query: RulesQuery<'_>,
    ability: &vizier_content_magic::AbilityDefinition,
    source: &ObjectReference,
    caster: Option<vizier_core::PlayerId>,
) -> Result<Vec<TypedValue>, EngineFault> {
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.captures == [vizier_content_magic::TriggerCapture::SpellCaster]
    }) {
        return Ok(vec![TypedValue::Player(
            caster.ok_or(EngineFault::ZoneTriggerMissingMetadata)?,
        )]);
    }
    if super::event_members::keeps(ability) {
        return super::event_members::targeted(query, ability, source);
    }
    let mut captures = vec![TypedValue::Object(source.clone())];
    if matches!(
        ability.trigger.as_ref().map(|t| t.captures.as_slice()),
        Some([vizier_content_magic::TriggerCapture::ReplicatePayments(_)
            | vizier_content_magic::TriggerCapture::ConspirePaid])
    ) {
        let count = if super::conspire_grant::is_conspire(query.pack.catalog(), ability.id) {
            1
        } else {
            super::replicate::captured_count(query, ability.id, source)?
        };
        captures.push(TypedValue::Integer(vizier_core::CheckedI64::new(
            i64::from(count),
        )));
    }
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.captures == [vizier_content_magic::TriggerCapture::PriorSpellsCastThisTurn]
    }) {
        // Zone-change observation runs before this cast's usage event.
        // The turn totals therefore already exclude the observed spell.
        let casts = query
            .active_game()
            .players
            .values()
            .try_fold(0_i64, |total, player| {
                total.checked_add(player.turn_usage.spells_cast.get())
            })
            .filter(|n| *n >= 0)
            .ok_or(EngineFault::ProgramEvaluation)?;
        captures.push(TypedValue::Integer(vizier_core::CheckedI64::new(casts)));
    }
    if let Some([vizier_content_magic::TriggerCapture::PriorQualifiedCasts(casts)]) =
        ability.trigger.as_ref().map(|t| t.captures.as_slice())
    {
        captures.push(TypedValue::Integer(prior_casts(query, *casts, caster)?));
    }
    if let Some(&[capture]) = ability
        .trigger
        .as_ref()
        .map(|trigger| trigger.captures.as_slice())
        && capture.is_spell_payment()
    {
        let payment = super::mana_spent::source_payment(query, source);
        captures.push(TypedValue::Integer(payment.measure(capture).into()));
    }
    super::trigger_event_values::add_event_player(
        query.pack.catalog(),
        ability,
        vizier_content_magic::TriggerEventKind::SpellCast,
        caster,
        &mut captures,
    )?;
    Ok(captures)
}

/// The casts of one kind of spell this turn before the observed spell, whose
/// own cast is not counted yet. One pass over the players.
fn prior_casts(
    query: RulesQuery<'_>,
    casts: vizier_content_magic::PriorCasts,
    caster: Option<vizier_core::PlayerId>,
) -> Result<vizier_core::CheckedI64, EngineFault> {
    use super::evaluator::RuntimeQueries as _;
    let total = if casts.by_you {
        caster.and_then(|player| query.player_spells_cast_this_turn(player, Some(casts.qualifier)))
    } else {
        query
            .active_game()
            .players
            .keys()
            .try_fold(0_i64, |total, player| {
                total.checked_add(
                    query.player_spells_cast_this_turn(*player, Some(casts.qualifier))?,
                )
            })
    };
    total
        .filter(|n| *n >= 0)
        .map(vizier_core::CheckedI64::new)
        .ok_or(EngineFault::ProgramEvaluation)
}

#[cfg(test)]
#[path = "storm_tests.rs"]
pub(in crate::game) mod tests;
