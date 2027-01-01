//! A copied card uses the ordinary casting continuation, with explicit copy provenance.
#![forbid(clippy::wildcard_enum_match_arm)]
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
            creator: crate::game::object_provenance::creator_of_copy(self.engine, source),
            established_at: timestamp,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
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

/// The staged creation of the copies of an offer (rule 707.12): each copy is
/// made where its card is.
pub(super) struct Copies {
    pub state: crate::state::MagicState,
    pub initial: super::InitialPlan,
    pub events: Vec<crate::state::CommittedEvent>,
    pub objects: Vec<ObjectId>,
}

/// Make `times` copies of each card. One plan holds every creation, so the
/// work is linear in the number of copies.
pub(super) fn offer_copies(
    view: &MagicEngine,
    resolving: ObjectId,
    cause: crate::state::CauseRef,
    player: PlayerId,
    cards: &[ObjectId],
    times: u8,
) -> Result<Copies, EngineFault> {
    let (creations, copies) = creations(view, player, cards, times)?;
    let mut plan = super::resolution_prefix(view, resolving);
    plan.before.extend(creations);
    let (state, initial, events) = stage_prepared(view, resolving, cause, plan)?;
    Ok(Copies {
        state,
        initial,
        events,
        objects: copies,
    })
}

/// The events that create the copies, and the objects they create.
fn creations(
    view: &MagicEngine,
    player: PlayerId,
    cards: &[ObjectId],
    times: u8,
) -> Result<(Vec<MagicEventKind>, Vec<ObjectId>), EngineFault> {
    let count = cards.len().saturating_mul(usize::from(times));
    if count > usize::from(vizier_rules::MAXIMUM_OFFERED_PLAYS) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let ids = view
        .state
        .objects()
        .next_ids_with_limit(count, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    let sources = cards
        .iter()
        .flat_map(|&card| std::iter::repeat_n(card, usize::from(times)));
    let mut creations = Vec::with_capacity(count);
    for (source, &copy) in sources.zip(ids.iter()) {
        let object = vizier_engine::object_copy::create(
            &mut Factory {
                engine: view,
                copy,
                controller: player,
            },
            &ObjectReference::Live(source),
        )?;
        creations.push(MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: RegionPlacement::Top,
        });
    }
    Ok((creations, ids))
}

#[cfg(test)]
#[path = "resolution_evaluation_copy_card_tests.rs"]
mod tests;

/// Whether the object is a copy of a card that exists outside the stack.
pub(super) fn is_card_copy(engine: &MagicEngine, object: ObjectId) -> bool {
    copied_card(engine, object).is_some()
}

/// The card that a copy of a card was made from.
pub(super) fn copied_card(engine: &MagicEngine, object: ObjectId) -> Option<ObjectId> {
    let card = engine
        .state
        .active_object(object)?
        .representation
        .card_like()?;
    if !matches!(
        card.substrate,
        CardSubstrate::Virtual {
            kind: VirtualObjectKind::SpellCopy,
            ..
        }
    ) {
        return None;
    }
    match card.copy.as_ref()?.copied_from {
        ObjectReference::Live(source) => Some(source),
        ObjectReference::LastKnown(_) => None,
    }
}

/// The remaining cards of a copy offer must themselves be copies. A
/// recipient cannot replace one with its original (or drop an unplayed
/// copy). For a single original, each earlier cast is still on the stack
/// while the offer is open (rules 608.2g and 707.12).
pub(super) fn validate_offer(
    engine: &MagicEngine,
    resolving: ObjectId,
    request: &DrawCastInstruction,
    drawn: &[ObjectId],
    plays: u16,
) -> Result<(), EngineFault> {
    let Some(offer) = request
        .offer
        .as_ref()
        .filter(|offer| offer.terms.copies > 0)
    else {
        return Ok(());
    };
    let invalid = EngineFault::InvalidInFlightChoices;
    if drawn.is_empty() {
        return Err(invalid);
    }
    let mut remaining = std::collections::BTreeMap::new();
    for &id in drawn {
        let source = copied_card(engine, id).ok_or(EngineFault::InvalidInFlightChoices)?;
        let original = engine
            .state
            .active_object(source)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let copy = engine
            .state
            .active_object(id)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let card = copy
            .representation
            .card_like()
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let values = crate::state::copiable_values_for_object(
            original,
            engine.pack.catalog(),
            &engine.characteristic_rules,
        )
        .map_err(|_| EngineFault::InvalidInFlightChoices)?;
        if original.location != copy.location
            || !matches!(copy.role, ObjectRole::ZoneCard)
            || engine.owner(id) != Some(request.player)
            || card.card_definition() != engine.card_definition(source)
            || card
                .copy
                .as_ref()
                .is_none_or(|state| state.copiable != values || !state.beneath.is_empty())
        {
            return Err(invalid);
        }
        let count = remaining.entry(source).or_insert(0_usize);
        *count += 1;
        if *count > usize::from(offer.terms.copies) {
            return Err(invalid);
        }
    }
    if let [source] = request.drawn.as_slice()
        && engine
            .state
            .active_object(*source)
            .is_some_and(|row| row.location == engine.location(ZoneKind::Exile, None))
    {
        let spent = request
            .count
            .checked_sub(plays)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        // An older spell below this resolution cannot account for a play.
        let earlier = engine
            .rules_query()
            .stack_objects()
            .iter()
            .rev()
            .take_while(|&&spell| spell != resolving)
            .filter(|&&spell| copied_card(engine, spell) == Some(*source))
            .count();
        if usize::from(spent) + drawn.len() != usize::from(offer.terms.copies)
            || earlier != usize::from(spent)
        {
            return Err(invalid);
        }
    }
    Ok(())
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
                object: Box::new(object),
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
