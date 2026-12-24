#![forbid(clippy::wildcard_enum_match_arm)]
//! Return an Aura card from its owner's graveyard, already attached on entry.
//! The card is the source itself, or the source's first departed incarnation.
#[cfg(test)]
#[path = "aura_return_attached_tests.rs"]
pub(in crate::game) mod tests;

use super::core_action_plan::CoreActionSink;
use super::evaluator::{RuntimeLookup, RuntimeQueries};
use super::{EngineFault, MagicEngine};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, RelationEndpoint, TargetRef, ZoneKind,
};

pub(super) fn plan(
    engine: &MagicEngine,
    source: &ObjectReference,
    host: &ObjectReference,
    controller: vizier_core::PlayerId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let ObjectReference::Live(host) = host else {
        return Ok(());
    };
    if !engine.state.objects().get(*host).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    ) {
        return Ok(());
    }
    let query = engine.rules_query();
    let Some(owner) = query.reference_owner(source) else {
        return Ok(());
    };
    let graveyard = engine.location(ZoneKind::Graveyard, Some(owner));
    // An ability that functions in the graveyard names its own card.
    if let ObjectReference::Live(card) = source
        && engine
            .state
            .objects()
            .get(*card)
            .is_some_and(|object| object.location == graveyard)
    {
        return attach_on_entry(engine, *card, *host, controller, sink);
    }
    let RuntimeLookup::Present(ObjectReference::Live(aura)) =
        query.immediate_successor_in_region(source, graveyard)
    else {
        return Ok(());
    };
    if !engine
        .card_definition(aura)
        .is_some_and(|definition| engine.pack.is_aura(definition))
    {
        return Ok(());
    }
    let Some(request) = super::zone_move::plan(
        query,
        &TargetRef::Object(aura),
        engine.location(ZoneKind::Battlefield, None),
        controller,
    )?
    else {
        return Ok(());
    };
    let batch = engine
        .zone_batch(&[request])
        .map_err(|_| EngineFault::ZoneChange)?;
    let Some(successor) = batch
        .transitions
        .iter()
        .find(|transition| transition.old_object == aura)
        .and_then(|transition| transition.successors.first())
    else {
        return Ok(());
    };
    let new_aura = successor.object.id;
    let mut preview = engine.state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let environment = engine.query_environment();
    let query = environment.query(&preview);
    let Some(ability) = query.aura_spell_ability(new_aura) else {
        return Ok(());
    };
    let Some(group) = ability.targets.first() else {
        return Ok(());
    };
    if !query.can_attach_aura(new_aura, *host)
        || !super::state_based::valid_aura_target(
            &preview,
            environment,
            new_aura,
            &group.predicate,
            RelationEndpoint::Object(*host),
        )?
    {
        return Ok(());
    }
    sink.mutations.push(MagicEventKind::ZoneChanged(batch));
    sink.mutations
        .push(super::aura_resolution::attachment_event(
            engine, new_aura, *host,
        )?);
    Ok(())
}

/// The entry binding refuses an illegal host, and then the card stays in
/// the graveyard (rule 303.4i).
fn attach_on_entry(
    engine: &MagicEngine,
    aura: vizier_core::ObjectId,
    host: vizier_core::ObjectId,
    controller: vizier_core::PlayerId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if !engine
        .card_definition(aura)
        .is_some_and(|definition| engine.pack.is_aura(definition))
    {
        return Ok(());
    }
    let request = super::zone_move::plan(
        engine.rules_query(),
        &TargetRef::Object(aura),
        engine.location(ZoneKind::Battlefield, None),
        controller,
    )?;
    sink.conditional_zone_moves.extend(request.map(|request| {
        super::command::ConditionalZoneMovePlan::AttachOnEntry {
            request,
            host: TargetRef::Object(host),
        }
    }));
    Ok(())
}

pub(super) fn valid_capture(
    ability: &vizier_content_magic::AbilityDefinition,
    catalog: &vizier_content_magic::DefinitionCatalog,
    values: &[crate::state::TypedValue],
) -> bool {
    use vizier_content_magic::{AbilityLinkRole, TriggerEventKind, TriggerStep, TriggerSubject};
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let Some(link) = ability.link else {
        return false;
    };
    let Some(other) = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    let Some(other_program) = other.programs.resolution.and_then(|id| catalog.program(id)) else {
        return false;
    };
    if !matches!(values, [crate::state::TypedValue::Object(_)]) || ability.owner != other.owner {
        return false;
    }
    match link.role {
        AbilityLinkRole::LinkedReference => {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.subject == TriggerSubject::AttachedObject
                && vizier_content_magic::delayed_aura_return::valid_pair(catalog, ability)
                && *program == vizier_content_magic::delayed_aura_return::primary_program()
                && *other_program
                    == vizier_content_magic::delayed_aura_return::delayed_return_program()
        }
        AbilityLinkRole::Pair => {
            trigger.event == TriggerEventKind::StepOrPhase
                && trigger.step == Some(TriggerStep::End)
                && trigger.subject == TriggerSubject::Any
                && vizier_content_magic::delayed_aura_return::valid_pair(catalog, other)
                && *program == vizier_content_magic::delayed_aura_return::delayed_return_program()
                && *other_program == vizier_content_magic::delayed_aura_return::primary_program()
        }
        AbilityLinkRole::Exiler | AbilityLinkRole::Imprint | AbilityLinkRole::Custom(_) => false,
    }
}
