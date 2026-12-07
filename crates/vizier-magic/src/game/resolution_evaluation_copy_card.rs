//! A copied card uses the ordinary casting continuation, with explicit copy provenance.
use super::{EngineFault, MagicEngine, Step, stage_prepared};
use crate::game::command::BoundaryPlan;
use crate::state::{
    CardSubstrate, CopyState, DrawCastInstruction, EvaluationRequest, MagicEventKind,
    ObjectProvenance, ObjectReference, ObjectRole, ObjectState, RegionPlacement, Representation,
    TargetRef, VirtualObjectKind, ZoneChangeContext, ZoneChangeRequest, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

struct Factory<'a> {
    engine: &'a MagicEngine,
    copy: ObjectId,
    controller: PlayerId,
}
impl vizier_engine::object_copy::CopyFactory for Factory<'_> {
    type Source = ObjectReference;
    type Values = crate::state::CopiableValues;
    type Copy = ObjectState;
    type Error = EngineFault;
    fn snapshot(&self, source: &ObjectReference) -> Result<Self::Values, EngineFault> {
        let object = self
            .engine
            .rules_query()
            .reference_object(source)
            .ok_or(EngineFault::StackObject)?;
        crate::state::copiable_values_for_object(
            object,
            self.engine.pack.catalog(),
            &self.engine.characteristic_rules,
        )
        .map_err(|_| EngineFault::Characteristics)
    }
    fn instantiate(
        &mut self,
        source: &ObjectReference,
        copiable: Self::Values,
    ) -> Result<ObjectState, EngineFault> {
        let mut object = self
            .engine
            .rules_query()
            .reference_object(source)
            .ok_or(EngineFault::StackObject)?
            .clone();
        let Representation::CardLike(card) = &mut object.representation else {
            return Err(EngineFault::SpellDefinition);
        };
        let definition = card.card_definition().ok_or(EngineFault::SpellDefinition)?;
        let event = self.engine.state.next_event;
        let timestamp = self.engine.state.next_timestamp;
        card.substrate = CardSubstrate::Virtual {
            definition,
            owner: self.controller,
            kind: VirtualObjectKind::SpellCopy,
            created_by: event,
        };
        card.copy = Some(Box::new(CopyState {
            copiable,
            copied_from: source.clone(),
            established_at: timestamp,
        }));
        object.id = self.copy;
        object.role = ObjectRole::ZoneCard;
        object.counters.clear();
        object.keyword_counter_stamps = None;
        object.designations.clear();
        object.provenance = ObjectProvenance::created(self.copy, event);
        object.created_at = timestamp;
        object.entered_location_at = timestamp;
        Ok(object)
    }
}

pub(super) fn step(
    view: &MagicEngine,
    resolving: ObjectId,
    evaluation: &mut crate::state::ProgramEvaluation,
    cause: crate::state::CauseRef,
    request: &DrawCastInstruction,
) -> Result<Step, EngineFault> {
    let copy = request
        .copy
        .as_ref()
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let TargetRef::Object(target) = copy.target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let query = view.rules_query();
    if !crate::game::token_damage_target::matches(
        query,
        &copy.target,
        crate::game::token_damage_target::for_stack(query, resolving),
    ) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let movement = ZoneChangeRequest::move_to(
        target,
        view.state.active_game_id(),
        view.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = crate::state::propose_zone_changes(
        &view.state,
        &ZoneChangeContext {
            catalog: view.pack.catalog(),
            characteristic_rules: &view.characteristic_rules,
        },
        &[movement],
    )
    .map_err(|_| EngineFault::ZoneChange)?;
    let mut plan = super::resolution_prefix(view, resolving);
    plan.before.push(MagicEventKind::ZoneChanged(batch));
    let (state, mut initial, mut events) = stage_prepared(view, resolving, cause, plan)?;
    let original = crate::game::zone_move::committed_arrivals(
        &events,
        &[target],
        view.location(ZoneKind::Exile, None),
    )
    .next()
    .map(|(_, arrival)| arrival.object.id)
    .ok_or(EngineFault::ZoneChange)?;
    let mut staged = view.clone();
    staged.state = state;
    let id = staged
        .state
        .objects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?[0];
    let object = vizier_engine::object_copy::create(
        &mut Factory {
            engine: &staged,
            copy: id,
            controller: request.player,
        },
        &ObjectReference::Live(original),
    )?;
    let (state, next_initial, next_events) = stage_prepared(
        &staged,
        resolving,
        cause,
        BoundaryPlan {
            before: vec![MagicEventKind::ObjectCreated {
                object,
                placement: RegionPlacement::Top,
            }],
            ..BoundaryPlan::default()
        },
    )?;
    staged.state = state;
    initial.mutations.extend(next_initial.mutations);
    events.extend(next_events);
    let mut retained = request.clone();
    retained.drawn = vec![id];
    *evaluation
        .requests
        .front_mut()
        .ok_or(EngineFault::InvalidResolutionEffect)? =
        EvaluationRequest::DrawCast(retained.clone());
    let mut result = super::draw_cast::step(&staged, resolving, evaluation, cause, &retained)?;
    initial.mutations.extend(result.initial.mutations);
    result.initial = initial;
    events.extend(result.events);
    result.events = events;
    Ok(result)
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    resolving: ObjectId,
    request: &DrawCastInstruction,
) -> Result<(), EngineFault> {
    let Some(copy) = &request.copy else {
        return Ok(());
    };
    let context = super::context::Context::load(engine.rules_query(), resolving)?;
    let (program, _) = engine
        .pack
        .verified_program(context.program())
        .ok_or(EngineFault::AbilityProgram)?;
    if *program != vizier_content_magic::convert_program::token_damage_copy_cast()
        || request.count != 1
        || request.drawn.len() != 1
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let ability = engine
        .rules_query()
        .resolution_ability(resolving)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if request.player != ability.controller
        || copy.convert_source != ability.source
        || ability
            .choices
            .target_groups
            .first()
            .is_none_or(|group| group.targets != [copy.target.clone()])
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let TargetRef::Object(target) = copy.target else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let card = engine
        .state
        .active_object(request.drawn[0])
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .representation
        .card_like()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let copied = card
        .copy
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let original = engine
        .rules_query()
        .reference_object(&copied.copied_from)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if original.provenance.prior_object != Some(target)
        || !matches!(card.substrate, CardSubstrate::Virtual { kind: VirtualObjectKind::SpellCopy, owner, .. } if owner == request.player)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(in crate::game) fn convert_after_cast(
    engine: &MagicEngine,
    copy: &crate::state::CopyCastInstruction,
    plan: &mut BoundaryPlan,
) -> Result<(), EngineFault> {
    if let ObjectReference::Live(source) = copy.convert_source {
        let target = TargetRef::Object(source);
        if crate::game::transform_guard::can_transform(engine.rules_query(), &target)? {
            crate::game::transform::push_mutation(engine.rules_query(), &target, &mut plan.after)?;
        }
    }
    Ok(())
}
