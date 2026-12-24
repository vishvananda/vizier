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
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.captures == [vizier_content_magic::TriggerCapture::SpellManaSpent]
    }) {
        captures.push(TypedValue::Integer(
            super::mana_spent::source_payment(query, source)
                .total()
                .into(),
        ));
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

#[cfg(test)]
#[path = "storm_tests.rs"]
pub(in crate::game) mod tests;
