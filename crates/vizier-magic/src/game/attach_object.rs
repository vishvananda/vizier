//! Resolution of a mandatory Aura reassignment.

use vizier_core::ObjectId;

use super::attached_object_move::{attachment, rehome_attachment};
use super::command::{BoundaryPlan, faulted};
use super::resolve::{start_resolving, stop_resolving};
use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, RelationEndpoint, RulesSource, TargetRef,
    ZoneChangeRequest,
};

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    aura: &TargetRef,
    target: &TargetRef,
) -> MagicOutcome {
    resolve_with_stack_exit(
        engine,
        meta,
        stack_object,
        source,
        aura,
        target,
        ZoneChangeRequest::retire(stack_object),
    )
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    aura: &TargetRef,
    target: &TargetRef,
) -> MagicOutcome {
    let Some(owner) = engine.owner(spell_object) else {
        return faulted(super::EngineFault::SpellOwner);
    };
    let stack_exit = match super::adventure_layout::resolved_spell_move(
        engine.rules_query(),
        spell_object,
        owner,
    ) {
        Ok(request) => request,
        Err(error) => return faulted(error),
    };
    resolve_with_stack_exit(
        engine,
        meta,
        spell_object,
        ObjectReference::Live(spell_object),
        aura,
        target,
        stack_exit,
    )
}

pub(super) fn resolve_source(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    target: &TargetRef,
) -> MagicOutcome {
    let after = match source_events(engine, &source, target) {
        Ok(events) => events,
        Err(error) => return faulted(error),
    };
    commit(
        engine,
        meta,
        stack_object,
        source,
        after,
        ZoneChangeRequest::retire(stack_object),
    )
}

/// The attachment rule produces the same mutations for ordinary and resumable IR resolution.
pub(super) fn source_events(
    engine: &MagicEngine,
    source: &ObjectReference,
    target: &TargetRef,
) -> Result<Vec<MagicEventKind>, super::EngineFault> {
    let ObjectReference::Live(attachment_source) = source else {
        return Ok(Vec::new());
    };
    if !engine.state.objects().get(*attachment_source).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    ) {
        return Ok(Vec::new());
    }
    if let TargetRef::Player(player) = target {
        return player_events(engine, *attachment_source, *player);
    }
    let TargetRef::Object(target) = target else {
        return Ok(Vec::new());
    };
    let is_aura = engine
        .card_definition(*attachment_source)
        .is_some_and(|id| engine.pack.is_aura(id));
    let legal = if is_aura {
        legal_attachment(engine, *attachment_source, *target)
    } else {
        legal_equipment_attachment(engine, *attachment_source, *target)
    };
    if !legal {
        return Ok(Vec::new());
    }
    object_events(engine, *attachment_source, *target)
}

fn player_events(
    engine: &MagicEngine,
    aura: ObjectId,
    player: vizier_core::PlayerId,
) -> Result<Vec<MagicEventKind>, super::EngineFault> {
    let Some(ability) = engine.rules_query().aura_spell_ability(aura) else {
        return Ok(Vec::new());
    };
    let Some(spec) = ability.targets.first() else {
        return Ok(Vec::new());
    };
    let current = engine
        .current_characteristics(aura)
        .map_err(|_| super::EngineFault::Characteristics)?;
    let is_aura = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Aura")
        .is_some_and(|id| current.type_line.subtypes.contains(&id));
    if !is_aura
        || !super::state_based::valid_aura_target(
            &engine.state,
            engine.query_environment(),
            aura,
            &spec.predicate,
            RelationEndpoint::Player(player),
        )?
    {
        return Ok(Vec::new());
    }
    let old = attachment(engine, aura);
    if old
        .as_ref()
        .is_some_and(|old| old.to == RelationEndpoint::Player(player))
    {
        return Ok(Vec::new());
    }
    let relation = match old.as_ref() {
        Some(old) => {
            MagicEventKind::RelationCreated(super::attached_object_move::rehome_attachment_to(
                engine,
                old,
                aura,
                RelationEndpoint::Player(player),
            )?)
        }
        None => super::aura_resolution::player_attachment_event(engine, aura, player)?,
    };
    let mut events = old
        .map(|old| MagicEventKind::RelationRemoved {
            relation: old.id,
            before: old,
        })
        .into_iter()
        .collect::<Vec<_>>();
    events.push(relation);
    Ok(events)
}

fn object_events(
    engine: &MagicEngine,
    aura: ObjectId,
    target: ObjectId,
) -> Result<Vec<MagicEventKind>, super::EngineFault> {
    match attachment(engine, aura) {
        Some(old) if old.to == RelationEndpoint::Object(target) => Ok(Vec::new()),
        Some(old) => {
            let relation = rehome_attachment(engine, &old, aura, target)?;
            Ok(vec![
                MagicEventKind::RelationRemoved {
                    relation: old.id,
                    before: old,
                },
                MagicEventKind::RelationCreated(relation),
            ])
        }
        None => Ok(vec![super::aura_resolution::attachment_event(
            engine, aura, target,
        )?]),
    }
}

pub(super) fn legal_equipment_attachment(
    engine: &MagicEngine,
    equipment: ObjectId,
    creature: ObjectId,
) -> bool {
    engine
        .rules_query()
        .can_attach_equipment(equipment, creature)
}

fn resolve_with_stack_exit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    aura: &TargetRef,
    target: &TargetRef,
    stack_exit: ZoneChangeRequest,
) -> MagicOutcome {
    let (TargetRef::Object(aura), TargetRef::Object(target)) = (aura, target) else {
        return finish_without_attach(engine, meta, stack_object, source, stack_exit);
    };
    if !legal_attachment(engine, *aura, *target) {
        return finish_without_attach(engine, meta, stack_object, source, stack_exit);
    }
    let after = match object_events(engine, *aura, *target) {
        Ok(events) => events,
        Err(error) => return faulted(error),
    };
    commit(engine, meta, stack_object, source, after, stack_exit)
}

fn legal_attachment(engine: &MagicEngine, aura: ObjectId, target: ObjectId) -> bool {
    let Some(definition) = engine.card_definition(aura) else {
        return false;
    };
    if engine.pack.is_aura(definition) {
        return engine.rules_query().can_attach_aura(aura, target);
    }
    let source_is_permanent = engine
        .state
        .objects()
        .get(aura)
        .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)));
    let target_is_permanent = matches!(
        engine
            .state
            .objects()
            .get(target)
            .map(|object| &object.role),
        Some(ObjectRole::Permanent(_))
    );
    if !source_is_permanent || !target_is_permanent {
        return false;
    }
    if !super::protection::protection_prevents_attachment(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        target,
        aura,
    )
    .is_ok_and(|protected| !protected)
    {
        return false;
    }
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature");
    engine.pack.has_subtype(definition, "Equipment")
        && creature.is_some_and(|creature| {
            engine
                .current_characteristics(target)
                .is_ok_and(|current| current.type_line.card_types.contains(&creature))
        })
}

fn finish_without_attach(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    stack_exit: ZoneChangeRequest,
) -> MagicOutcome {
    commit(engine, meta, stack_object, source, Vec::new(), stack_exit)
}

fn commit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    source: ObjectReference,
    mut after: Vec<MagicEventKind>,
    stack_exit: ZoneChangeRequest,
) -> MagicOutcome {
    after.push(stop_resolving(engine, stack_object));
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(source),
        BoundaryPlan {
            payment_prefix: Vec::new(),
            before: vec![start_resolving(engine, stack_object)],
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: vec![vec![stack_exit]],
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}
