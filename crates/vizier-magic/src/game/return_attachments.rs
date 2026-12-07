//! Magic's attachment legality hook around the common zone batch planner.
use super::command::{BoundaryPlan, faulted};
use super::evaluator::ProgramEffect;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    ObjectReference, ObjectRole, RelationEndpoint, RulesSource, StackAbilityState, TargetRef,
    ZoneChangeRequest, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn legal_return_attachment(
    engine: &MagicEngine,
    source: &ObjectReference,
    player: PlayerId,
    target: ObjectId,
) -> Result<bool, EngineFault> {
    if !engine.state.objects().get(target).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    ) {
        return Ok(false);
    }
    let ObjectReference::Live(source) = source else {
        return Ok(false);
    };
    let Some(request) = super::zone_move::plan(
        engine,
        &TargetRef::Object(*source),
        engine.location(ZoneKind::Battlefield, None),
        player,
    )?
    else {
        return Ok(false);
    };
    let batch = engine
        .zone_batch(std::slice::from_ref(&request))
        .map_err(|_| EngineFault::ZoneChange)?;
    let Some(returned_source) = batch
        .transitions
        .first()
        .and_then(|transition| transition.successors.first())
        .map(|successor| successor.object.id)
    else {
        return Ok(false);
    };
    let mut preview = engine.state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let queries = engine.query_environment();
    let Some(ability) = queries.query(&preview).aura_spell_ability(returned_source) else {
        return Ok(false);
    };
    let Some(group) = ability.targets.first() else {
        return Ok(false);
    };
    if !super::state_based::valid_aura_target(
        &preview,
        queries,
        returned_source,
        &group.predicate,
        RelationEndpoint::Object(target),
    )? {
        return Ok(false);
    }
    Ok(queries
        .query(&preview)
        .can_attach_aura(returned_source, target))
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    if !effects
        .iter()
        .any(|effect| matches!(effect, ProgramEffect::ReanimateTargetOnSourceHost { .. }))
    {
        return None;
    }
    Some(match plan(engine, ability.controller, effects) {
        Ok(mut plan) => {
            plan.before
                .push(super::resolve::start_resolving(engine, object));
            plan.zone_change_batches
                .push(vec![ZoneChangeRequest::retire(object)]);
            plan.after
                .push(super::resolve::stop_resolving(engine, object));
            engine.commit_with_state_based_plan(
                meta,
                RulesSource::Object(ability.source.clone()),
                plan,
                engine.priority_starter(),
            )
        }
        Err(error) => faulted(error),
    })
}

fn plan(
    engine: &MagicEngine,
    controller: PlayerId,
    effects: &[ProgramEffect],
) -> Result<BoundaryPlan, EngineFault> {
    let mut requests = Vec::new();
    let mut hosts = std::collections::BTreeMap::new();
    for effect in effects {
        let ProgramEffect::ReanimateTargetOnSourceHost {
            attachment: TargetRef::Object(attachment),
            source,
        } = effect
        else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let host = super::query::attached_object_for_reference(engine, source);
        let is_aura = engine
            .rules_query()
            .aura_spell_ability(*attachment)
            .is_some();
        if is_aura {
            let Some(host) = host else {
                continue;
            };
            if !legal_return_attachment(
                engine,
                &ObjectReference::Live(*attachment),
                controller,
                host,
            )? {
                continue;
            }
        }
        if let Some(request) = super::zone_move::plan(
            engine,
            &TargetRef::Object(*attachment),
            engine.location(ZoneKind::Battlefield, None),
            controller,
        )? {
            requests.push(request);
            if let Some(host) = host {
                hosts.insert(*attachment, host);
            }
        }
    }
    let batch = engine
        .zone_batch(&requests)
        .map_err(|_| EngineFault::ZoneChange)?;
    let mut preview = engine.state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let query = engine.query_environment().query(&preview);
    let mut attachments = Vec::new();
    for transition in &batch.transitions {
        let Some(host) = hosts.get(&transition.old_object).copied() else {
            continue;
        };
        let Some(successor) = transition.successors.first() else {
            continue;
        };
        let source = successor.object.id;
        if !matches!(&successor.object.role, ObjectRole::Permanent(_)) {
            continue;
        }
        let is_aura = query.aura_spell_ability(source).is_some();
        let host_present = query.object(host).is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out));
        let legal = host_present
            && if is_aura {
                query.can_attach_aura(source, host)
            } else {
                query.can_attach_equipment(source, host)
            };
        if legal {
            attachments.push((source, host));
        }
    }
    let after = super::aura_resolution::attachment_events(engine, &attachments)?;
    Ok(BoundaryPlan {
        zone_change_batches: (!requests.is_empty())
            .then_some(requests)
            .into_iter()
            .collect(),
        after,
        ..BoundaryPlan::default()
    })
}
