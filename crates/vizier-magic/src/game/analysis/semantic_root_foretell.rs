//! Restore only Foretell's public exile timing; other creation history is private.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{RootBinder, SemanticObjectState, SimulationError};
use crate::MagicEngine;
use crate::state::{ObjectState, Timestamp, ZoneKind};

pub(super) fn restore<H>(
    engine: &MagicEngine,
    row: &SemanticObjectState<H>,
    object: &mut ObjectState,
    binder: &RootBinder<'_>,
) -> Result<(), SimulationError> {
    if !row.foretell_timing_is_valid() {
        return Err(SimulationError::InvalidObservation);
    }
    if let Some(time) = row.foretold_at {
        if object.location != engine.location(ZoneKind::Exile, None) {
            return Err(SimulationError::InvalidObservation);
        }
        if let Some(card) = object
            .representation
            .card_like()
            .and_then(crate::state::CardLikeRepresentation::card_definition)
        {
            let profile = crate::SemanticOpaqueFaceDown {
                rule: crate::game::foretell::FORETELL_FACE_DOWN,
                cast_method: None,
                mask_payment: None,
            };
            if !profile.permits_card(&engine.pack, card) {
                return Err(SimulationError::InvalidObservation);
            }
        }
        let rank = binder
            .graph
            .history
            .timestamps
            .iter()
            .position(|value| *value == time)
            .ok_or(SimulationError::InvalidObservation)?;
        let created = Timestamp(
            binder.first.0 + u64::try_from(rank).map_err(|_| SimulationError::WorkBudget)?,
        );
        object.created_at = created;
        object.entered_location_at = created;
    }
    Ok(())
}

/// The public Foretell rule gives the owner knowledge of its own exiled card.
/// Cost-only opaque witnesses have no identity and receive no definition grant.
pub(super) fn install_knowledge(setup: &mut super::SemanticSetup) -> Result<(), SimulationError> {
    let engine = setup.engine();
    let mut owners = std::collections::BTreeMap::<_, Vec<_>>::new();
    for object in engine.objects_in(engine.location(ZoneKind::Exile, None)) {
        let state = engine
            .rules_query()
            .object(*object)
            .ok_or(SimulationError::InvalidObservation)?;
        if let Some(card) = state.representation.card_like()
            && card.face.face_down == Some(crate::game::foretell::FORETELL_FACE_DOWN)
            && card.card_definition().is_some()
        {
            let owner = engine
                .owner(*object)
                .ok_or(SimulationError::InvalidObservation)?;
            owners.entry(owner).or_default().push(*object);
        }
    }
    for (owner, objects) in owners {
        if let Some(event) = crate::game::knowledge::objects_mutation(
            setup.engine().rules_query(),
            &crate::state::RulesSource::Rule(crate::game::foretell::FORETELL_FACE_DOWN),
            owner,
            &objects,
        )
        .map_err(|_| SimulationError::InvalidObservation)?
        {
            setup.stage(vec![event]).map_err(super::setup_error)?;
        }
    }
    Ok(())
}
