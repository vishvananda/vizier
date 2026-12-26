//! A meld result consumes its two physical fronts, never a third result card.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{RootBinder, Row, SemanticSetup, SimulationError, setup_error};
use crate::state::{
    CardSubstrate, ComponentArrangement, MagicEventKind, ObjectRole, RegionPlacement,
    ZoneChangeContext, ZoneChangeRequest, ZoneKind,
};
use std::collections::{BTreeMap, VecDeque};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn pair(
    pack: &crate::CardPack,
    row: Row<'_>,
) -> Result<Option<vizier_content_magic::MeldPair>, SimulationError> {
    let Some(card) = row.representation.known() else {
        return Ok(None);
    };
    let result = match &card.substrate {
        CardSubstrate::Components {
            definition,
            components,
            arrangement: ComponentArrangement::Melded { result },
        } => {
            if definition != result || components.len() != 2 || row.permanent.is_none() {
                return Err(SimulationError::InvalidObservation);
            }
            *result
        }
        CardSubstrate::Components {
            arrangement:
                ComponentArrangement::Single { .. }
                | ComponentArrangement::Merged { .. }
                | ComponentArrangement::Mutated { .. },
            ..
        }
        | CardSubstrate::Opaque { .. }
        | CardSubstrate::Token { .. }
        | CardSubstrate::Virtual { .. } => return Ok(None),
    };
    pack.catalog()
        .meld_pair(result)
        .filter(|pair| pair.result == result)
        .map(Some)
        .ok_or(SimulationError::InvalidObservation)
}

pub(super) fn place(
    setup: &mut SemanticSetup,
    row: Row<'_>,
    witnesses: &mut BTreeMap<PlayerId, VecDeque<ObjectId>>,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    let pair = pair(&setup.engine().pack, row)?.ok_or(SimulationError::InvalidObservation)?;
    let witnesses = witnesses
        .get_mut(&row.owner)
        .ok_or(SimulationError::InvalidObservation)?;
    let cards = [witnesses.pop_front(), witnesses.pop_front()];
    let [Some(first), Some(second)] = cards else {
        return Err(SimulationError::InvalidObservation);
    };
    let engine = setup.engine();
    if [
        engine.card_definition(first),
        engine.card_definition(second),
    ] != pair.parts.map(Some)
    {
        return Err(SimulationError::InvalidObservation);
    }
    let requests = [first, second].map(|object| {
        ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    });
    let batch = engine
        .construction_batch(&requests)
        .map_err(|_| SimulationError::Construction)?;
    let exiled = [
        batch.transitions[0].successors[0].object.id,
        batch.transitions[1].successors[0].object.id,
    ];
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .map_err(setup_error)?;
    let engine = setup.engine();
    // Owner/control differences are restored after constructing the genuine pair.
    let join = crate::state::propose_meld_join(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        exiled,
        pair.result,
        row.owner,
        false,
    )
    .map_err(|_| SimulationError::Construction)?
    .ok_or(SimulationError::InvalidObservation)?;
    let MagicEventKind::ObjectCreated { object, .. } = &join.creation else {
        return Err(SimulationError::Construction);
    };
    let object = object.id;
    setup
        .stage(vec![
            MagicEventKind::ZoneChanged(join.retirement),
            join.creation,
        ])
        .map_err(setup_error)?;
    if binder.objects.insert(row.handle, object).is_some() {
        return Err(SimulationError::InvalidObservation);
    }
    super::captures::apply_recorded(setup, row, object, locations, binder, None)?;
    Ok(object)
}
