//! Public spell copies are created without a physical inventory witness.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{RootBinder, SemanticObjectState, SemanticSetup, SimulationError, setup_error};
use crate::state::{
    CardSubstrate, MagicEventKind, ObjectProvenance, ObjectRole, ObjectState, RegionPlacement,
    Representation, VirtualObjectKind, ZoneKind,
};
use crate::{AnalysisHandle, SemanticEffectBinder, SemanticLocationBindings};
use std::cell::RefCell;
use vizier_core::ObjectId;

pub(super) fn is_virtual<H>(row: &SemanticObjectState<H>) -> bool {
    row.representation
        .known()
        .is_some_and(|card| matches!(card.substrate, CardSubstrate::Virtual { .. }))
}

/// Physical rows consume an opening witness; derived and opaque rows do not.
pub(super) fn place(
    setup: &mut SemanticSetup,
    row: &SemanticObjectState<AnalysisHandle>,
    witnesses: &mut std::collections::BTreeMap<
        vizier_core::PlayerId,
        std::collections::VecDeque<ObjectId>,
    >,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
    completion: super::cost_root::RootCompletion<'_>,
) -> Result<ObjectId, SimulationError> {
    if super::melded::pair(&setup.engine().pack, row)?.is_some() {
        return super::melded::place(setup, row, witnesses, locations, binder);
    }
    if is_virtual(row) {
        return create(setup, row, locations, binder);
    }
    if super::opaque::cost_row(completion, row) {
        return super::opaque::create(setup, row, locations, binder);
    }
    let witness = witnesses
        .get_mut(&row.owner)
        .and_then(std::collections::VecDeque::pop_front)
        .ok_or(SimulationError::InvalidObservation)?;
    let object = super::place(setup, row, witness, locations, binder)?;
    super::mutated::restore(setup, row, object, witnesses, binder)?;
    Ok(object)
}

pub(super) fn create(
    setup: &mut SemanticSetup,
    row: &SemanticObjectState<AnalysisHandle>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    let id = next_object(setup)?;
    if binder.objects.insert(row.handle, id).is_some() {
        return Err(SimulationError::InvalidObservation);
    }
    // Live cross-object copy bindings install after every live and retained occurrence.
    stage_object(setup, row, locations, binder, id, false)?;
    Ok(id)
}

/// Stand a departed copy or dungeon in its recorded zone before native
/// retirement.
pub(super) fn create_departed(
    setup: &mut SemanticSetup,
    row: &crate::SemanticSnapshotIdentity,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    if row.representation.is_token() || !row.representation.leaves_no_card() {
        return Err(SimulationError::InvalidObservation);
    }
    let id = next_object(setup)?;
    stage_object(setup, row, locations, binder, id, true)?;
    Ok(id)
}

fn next_object(setup: &SemanticSetup) -> Result<ObjectId, SimulationError> {
    Ok(setup
        .engine()
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| SimulationError::WorkBudget)?[0])
}

fn stage_object<H>(
    setup: &mut SemanticSetup,
    row: &SemanticObjectState<H>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
    id: ObjectId,
    retain_copy: bool,
) -> Result<(), SimulationError> {
    let known = row
        .representation
        .known()
        .ok_or(SimulationError::InvalidObservation)?;
    let CardSubstrate::Virtual {
        definition,
        kind,
        owner,
        ..
    } = known.substrate
    else {
        return Err(SimulationError::InvalidObservation);
    };
    let engine = setup.engine();
    let location = locations.location(&row.location)?;
    match kind {
        VirtualObjectKind::SpellCopy => {}
        VirtualObjectKind::RulesCreated => {
            if !engine.pack.catalog().dungeons.contains_key(&definition)
                || engine
                    .active_game()
                    .regions
                    .get(location.region)
                    .is_none_or(|region| region.kind != ZoneKind::Command)
                || location.container.is_some()
            {
                return Err(SimulationError::IncompleteKnowledge);
            }
        }
        VirtualObjectKind::Conjured => {
            let conjurable = engine.pack.catalog().can_conjure_named(definition)
                || engine.pack.conjures_duplicates();
            if !conjurable || location.container.is_some() {
                return Err(SimulationError::InvalidObservation);
            }
        }
    }
    // A copy of a permanent spell keeps its virtual substrate and copiable
    // values when it resolves as a token on the battlefield.
    let permanent_spell_copy = kind == VirtualObjectKind::SpellCopy
        && known.copy.is_some()
        && location.container.is_none()
        && engine
            .active_game()
            .regions
            .get(location.region)
            .is_some_and(|region| region.kind == ZoneKind::Battlefield);
    if row.owner != owner
        || (row.permanent.is_some() && !permanent_spell_copy && kind != VirtualObjectKind::Conjured)
        || !engine
            .pack
            .catalog()
            .card(definition)
            .is_some_and(|card| card.faces.contains(&known.face.face))
    {
        return Err(SimulationError::InvalidObservation);
    }
    let mut representation = known.clone();
    if !retain_copy {
        representation.copy = None;
    }
    let representation = {
        let binder = RefCell::new(&mut *binder);
        representation.try_map_references(
            |reference| binder.borrow_mut().object(reference),
            |_| Err(SimulationError::InvalidObservation),
            |time| SemanticEffectBinder::timestamp(*binder.borrow_mut(), *time),
            |event| SemanticEffectBinder::event(*binder.borrow_mut(), *event),
        )?
    };
    let mut role = super::super::retained_construction::reconstruct_object_role(
        engine,
        row,
        None,
        location,
        known.face.cast_method,
        binder,
        None,
    )?;
    if let ObjectRole::Spell(spell) = &mut role {
        spell.program = crate::game::query_spell_program::program_for_ability(
            &engine.pack,
            engine
                .pack
                .spell_ability_definition_for_face(known.face.face),
            &spell.choices,
        );
    }
    let designations = super::designations::before_abilities(&row.designations, binder);
    let object = ObjectState {
        id,
        game: engine.state.active_game_id(),
        location,
        representation: Representation::CardLike(representation),
        role,
        counters: row.counters.clone(),
        keyword_counter_stamps:
            super::super::retained_construction::restore_keyword_counter_stamps(row, binder)?,
        designations: super::root_designations(engine, &designations, binder, None)?.into(),
        provenance: ObjectProvenance::created(id, engine.state.next_event),
        created_at: engine.state.next_timestamp,
        entered_location_at: engine.state.next_timestamp,
    };
    let placement = if retain_copy {
        super::resolving::visit_placement(engine, location)
    } else {
        RegionPlacement::Top
    };
    setup
        .stage(vec![MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement,
        }])
        .map_err(setup_error)
}

pub(super) fn set_row_face<H>(
    setup: &mut SemanticSetup,
    row: &SemanticObjectState<H>,
    object: ObjectId,
) -> Result<(), SimulationError> {
    let before_face = setup
        .engine()
        .rules_query()
        .object(object)
        .and_then(|state| state.representation.card_like())
        .ok_or(SimulationError::Construction)?
        .face
        .clone();
    let after_face = match &row.representation {
        crate::SemanticRowRepresentation::Known(value) => value.face.clone(),
        crate::SemanticRowRepresentation::OpaqueFaceDown(value) => {
            if !value.supported_public_profile()
                || !setup
                    .engine()
                    .characteristic_rules
                    .supports_face_down(value.rule)
            {
                return Err(SimulationError::InvalidObservation);
            }
            let mut face = before_face.clone();
            face.face_down = Some(value.rule);
            face.cast_method = value.cast_method;
            face.mask_payment = value.mask_payment.clone().map(Box::new);
            face
        }
    };
    if before_face != after_face {
        setup
            .stage(vec![MagicEventKind::FaceStateChanged {
                object,
                before: before_face,
                after: after_face,
            }])
            .map_err(setup_error)?;
    }
    Ok(())
}
