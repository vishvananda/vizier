//! Copy exceptions modify copiable values; delayed exile locks the token incarnation.
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::evaluator::{CoreActionEffect, ProgramCapture, ProgramCaptureValue};
use super::{EngineFault, MagicEngine};
use crate::state::{MagicEventKind, ObjectReference, Representation};

pub(super) fn plan(
    engine: &MagicEngine,
    context: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let CoreActionEffect::TokenCopyWithKeywordException {
        source,
        definition,
        controller,
        keyword,
        loses_soulbond,
        ability,
        boundary,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let mut events = super::token_creation::plan_copy_reference_after(
        engine,
        &context.source,
        *controller,
        *definition,
        source,
        sink.mutations,
    )?;
    let added = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(EngineFault::AbilityDefinition)?;
    let mut tokens = Vec::new();
    for event in &mut events {
        let MagicEventKind::ObjectCreated { object, .. } = event else {
            return Err(EngineFault::Arena);
        };
        if !super::token_creation::of_definition(object, *definition) {
            // A replacement copy keeps its own copiable values. The later
            // instruction can still refer to this newly created copy.
            if object
                .representation
                .card_like()
                .is_some_and(|card| card.copy.is_some())
            {
                tokens.push(object.id);
            }
            continue;
        }
        let token = object.id;
        let Representation::CardLike(representation) = &mut object.representation else {
            return Err(EngineFault::Characteristics);
        };
        // A token that a count rule adds or puts in its place is no copy.
        let Some(copy) = representation.copy.as_mut() else {
            continue;
        };
        tokens.push(token);
        if !copy.copiable.keywords.contains(&added) {
            copy.copiable.keywords.push(added);
        }
        copy.copiable.keywords.sort();
        if *loses_soulbond {
            if let Some(removed) = engine.pack.catalog().registries.keywords.id_for("Soulbond") {
                copy.copiable.keywords.retain(|keyword| *keyword != removed);
            }
            copy.copiable.abilities.retain(|id| {
                engine.pack.catalog().ability(*id).is_none_or(|ability| {
                    ability.trigger.as_ref().is_none_or(|trigger| {
                        trigger.intervening_condition
                            != Some(
                                vizier_content_magic::TriggerConditionDefinition::SoulbondAvailable,
                            )
                    })
                })
            });
        }
    }
    for token in tokens {
        let effect_id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        events.push(super::schedule::program_event(
            engine.rules_query(),
            effect_id,
            super::schedule::ScheduledProgramContext {
                source: context.source.clone(),
                controller: *controller,
                provenance_program: context.program,
            },
            *ability,
            *boundary,
            &[ProgramCapture {
                tag: 0,
                value: ProgramCaptureValue::Object(ObjectReference::Live(token)),
            }],
        )?);
    }
    sink.mutations.extend(events);
    Ok(())
}
