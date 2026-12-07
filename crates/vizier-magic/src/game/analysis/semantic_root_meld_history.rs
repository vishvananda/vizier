//! Historical meld witnesses contain two fronts and no physical result card.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{SemanticSetup, SemanticSnapshotIdentity, SimulationError, setup_error};
use crate::state::{
    CardSubstrate, ComponentArrangement, MagicEventKind, ObjectRole, RegionPlacement,
    ZoneChangeContext, ZoneKind,
};
use vizier_content_magic::CardDefId;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn create(
    setup: &mut SemanticSetup,
    snapshot: &SemanticSnapshotIdentity,
    owner: PlayerId,
    definition: CardDefId,
) -> Result<ObjectId, SimulationError> {
    let meld = snapshot
        .representation
        .known()
        .and_then(|card| match &card.substrate {
            CardSubstrate::Components {
                arrangement: ComponentArrangement::Melded { result },
                components,
                ..
            } => Some((*result, components.len())),
            CardSubstrate::Components {
                arrangement:
                    ComponentArrangement::Single { .. }
                    | ComponentArrangement::Merged { .. }
                    | ComponentArrangement::Mutated { .. },
                ..
            }
            | CardSubstrate::Token { .. }
            | CardSubstrate::Virtual { .. }
            | CardSubstrate::Opaque { .. } => None,
        });
    let Some((result, count)) = meld else {
        let location = setup.engine().location(ZoneKind::Library, Some(owner));
        return add(setup, definition, owner, location);
    };
    if definition != result || count != 2 || snapshot.permanent.is_none() {
        return Err(SimulationError::InvalidObservation);
    }
    let pair = setup
        .engine()
        .pack
        .catalog()
        .meld_pair(result)
        .filter(|pair| pair.result == result)
        .ok_or(SimulationError::InvalidObservation)?;
    let exile = setup.engine().location(ZoneKind::Exile, None);
    let first = add(setup, pair.parts[0], owner, exile)?;
    let second = add(setup, pair.parts[1], owner, exile)?;
    let engine = setup.engine();
    let join = crate::state::propose_meld_join(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        [first, second],
        result,
        owner,
        false,
    )
    .map_err(|_| SimulationError::Construction)?
    .ok_or(SimulationError::InvalidObservation)?;
    let MagicEventKind::ObjectCreated { object, .. } = &join.creation else {
        return Err(SimulationError::Construction);
    };
    let id = object.id;
    setup
        .stage(vec![
            MagicEventKind::ZoneChanged(join.retirement),
            join.creation,
        ])
        .map_err(setup_error)?;
    Ok(id)
}
fn add(
    setup: &mut SemanticSetup,
    definition: CardDefId,
    owner: PlayerId,
    location: crate::state::ObjectLocation,
) -> Result<ObjectId, SimulationError> {
    setup
        .add_physical_card(
            definition,
            owner,
            location,
            ObjectRole::ZoneCard,
            RegionPlacement::Top,
        )
        .map_err(setup_error)?;
    setup
        .engine()
        .objects_in(location)
        .last()
        .copied()
        .ok_or(SimulationError::Construction)
}
