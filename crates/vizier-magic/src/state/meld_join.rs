//! CR 701.42: two genuine, exiled physical fronts become one permanent.
use super::{
    CardSubstrate, ComponentArrangement, DamageState, FaceOrientation, MagicEventKind, MagicState,
    ObjectRole, ObjectState, PermanentState, RegionPlacement, Representation, ZoneChangeBatch,
    ZoneChangeContext, ZoneChangeError, ZoneChangeRequest, ZoneKind, propose_zone_changes,
};
use std::sync::Arc;
use vizier_content_magic::CardDefId;
use vizier_core::{ObjectId, PlayerId};

/// These events must be committed together in the enclosing resolution
/// transaction. Exile replacements and the printed name/ownership condition
/// have already been processed before calling this procedure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeldJoinPlan {
    pub retirement: ZoneChangeBatch,
    pub creation: MagicEventKind,
}

/// Return no plan for tokens, copies of unrelated physical cards or cards that
/// did not reach exile. A malformed catalog or component graph is an error.
///
/// # Errors
/// Returns a zone-change error if the component inventory is inconsistent.
pub fn propose_meld_join(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    objects: [ObjectId; 2],
    result: CardDefId,
    controller: PlayerId,
    tapped: bool,
) -> Result<Option<MeldJoinPlan>, ZoneChangeError> {
    if objects[0] == objects[1] {
        return Ok(None);
    }
    let pair = context
        .catalog
        .meld_pair(result)
        .filter(|pair| pair.result == result)
        .ok_or(ZoneChangeError::ComponentMismatch)?;
    let printed = context
        .catalog
        .card(result)
        .ok_or(ZoneChangeError::ComponentMismatch)?;
    let mut physical = Vec::new();
    let mut definitions = Vec::new();
    let mut template = None;
    let mut game = None;
    for id in objects {
        let Some(object) = state.objects().get(id) else {
            return Ok(None);
        };
        if game.is_some_and(|game| game != object.game)
            || state
                .instances
                .get(object.game)
                .and_then(|game| game.regions.get(object.location.region))
                .is_none_or(|region| region.kind != ZoneKind::Exile)
        {
            return Ok(None);
        }
        game = Some(object.game);
        let Some(card) = object.representation.card_like() else {
            return Ok(None);
        };
        let CardSubstrate::Components {
            components,
            arrangement: ComponentArrangement::Single { component },
            ..
        } = &card.substrate
        else {
            return Ok(None);
        };
        if components.as_slice() != [*component] {
            return Err(ZoneChangeError::ComponentMismatch);
        }
        let part = state
            .components
            .get(*component)
            .ok_or(ZoneChangeError::MissingCardComponent)?;
        if part.current_object != Some(id) {
            return Err(ZoneChangeError::ComponentMismatch);
        }
        let owner = super::event_component_creation::owner(state, part.owner)
            .ok_or(ZoneChangeError::ComponentMismatch)?;
        if owner != controller {
            return Ok(None);
        }
        physical.push((*component, owner));
        definitions.push(part.definition);
        template = Some(object.clone());
    }
    definitions.sort();
    if definitions.as_slice() != pair.parts {
        return Ok(None);
    }
    let components = vizier_engine::component_join::owned_union(&controller, physical)
        .map_err(|_| ZoneChangeError::ComponentMismatch)?;
    let retirement = propose_zone_changes(state, context, &objects.map(ZoneChangeRequest::retire))?;
    let mut preview = state.clone();
    for transition in &retirement.transitions {
        preview
            .objects_mut()
            .remove(transition.old_object)
            .map_err(|_| ZoneChangeError::ComponentMismatch)?;
    }
    let id = preview
        .objects()
        .next_ids(1)
        .map_err(|_| ZoneChangeError::ComponentMismatch)?[0];
    let mut object: ObjectState = template.ok_or(ZoneChangeError::ComponentMismatch)?;
    let game = state
        .instances
        .get(object.game)
        .ok_or(ZoneChangeError::ComponentMismatch)?;
    let battlefield = game
        .regions
        .iter()
        .find_map(|(id, region)| (region.kind == ZoneKind::Battlefield).then_some(id))
        .ok_or(ZoneChangeError::ComponentMismatch)?;
    object.id = id;
    object.location = super::ObjectLocation {
        region: battlefield,
        container: None,
    };
    let Representation::CardLike(card) = &mut object.representation else {
        unreachable!()
    };
    card.substrate = CardSubstrate::Components {
        definition: result,
        components: Arc::new(components),
        arrangement: ComponentArrangement::Melded { result },
    };
    card.face.face = printed.default_face;
    card.face.face_down = None;
    card.face.orientation = FaceOrientation::Normal;
    card.face.cast_method = None;
    card.face.mask_payment = None;
    card.copy = None;
    let timestamp = state.next_timestamp;
    object.role = ObjectRole::Permanent(PermanentState {
        base_controller: controller,
        controlled_since: timestamp,
        tapped,
        tap_state_epoch: timestamp,
        phased_out: false,
        damage: DamageState {
            marked: 0.into(),
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: timestamp,
        last_declared_attacker_turn: None,
    });
    object.counters.clear();
    object.keyword_counter_stamps = None;
    object
        .designations
        .retain(|row| super::perpetual::is_record(row.kind));
    object.created_at = timestamp;
    object.entered_location_at = timestamp;
    // The template is the selected partner. Its physical lineage continues
    // through the combined permanent, independent of the slot used for it.
    object.provenance.created_by = state.next_event;
    object.provenance.prior_object = None;
    Ok(Some(MeldJoinPlan {
        retirement,
        creation: MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: RegionPlacement::Top,
        },
    }))
}

pub(crate) mod component_creation {
    //! Physical inventories admitted by the object-creation reducer.
    use crate::state::{
        ComponentArrangement, ComponentOwner, EventApplyError, MagicState, ObjectState,
    };
    use vizier_content_magic::CardDefId;

    pub(crate) fn owner(
        state: &MagicState,
        owner: ComponentOwner,
    ) -> Option<vizier_core::PlayerId> {
        match owner {
            ComponentOwner::Player(player) => Some(player),
            ComponentOwner::Binding(binding) => state
                .owner_bindings
                .get(binding)
                .map(|binding| binding.effective_owner),
        }
    }

    pub(crate) fn validate(
        state: &MagicState,
        object: &ObjectState,
        definition: CardDefId,
        components: &[crate::state::CardComponentId],
        arrangement: &ComponentArrangement,
    ) -> Result<(), EventApplyError> {
        if let ComponentArrangement::Melded { result } = arrangement {
            let crate::state::ObjectRole::Permanent(permanent) = &object.role else {
                return Err(EventApplyError::Precondition);
            };
            if components.len() != 2 || *result != definition {
                return Err(EventApplyError::Precondition);
            }
            let mut inventory = Vec::new();
            let mut printed = std::collections::BTreeSet::new();
            for id in components {
                let part = state
                    .components
                    .get(*id)
                    .ok_or(EventApplyError::UnknownComponent)?;
                if !printed.insert(part.definition) || part.definition == definition {
                    return Err(EventApplyError::Precondition);
                }
                inventory.push((
                    *id,
                    owner(state, part.owner).ok_or(EventApplyError::Precondition)?,
                ));
            }
            vizier_engine::component_join::owned_union(&permanent.base_controller, inventory)
                .map_err(|_| EventApplyError::Precondition)?;
        } else {
            for id in components {
                if state
                    .components
                    .get(*id)
                    .ok_or(EventApplyError::UnknownComponent)?
                    .definition
                    != definition
                {
                    return Err(EventApplyError::Precondition);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn outside(
        state: &MagicState,
        object: &ObjectState,
    ) -> Result<
        Vec<(
            crate::state::CardComponentId,
            crate::state::GameInstanceId,
            vizier_core::PlayerId,
        )>,
        EventApplyError,
    > {
        Ok(match &object.representation {
            crate::state::Representation::CardLike(card) => match &card.substrate {
                crate::state::CardSubstrate::Components {
                    definition,
                    components,
                    arrangement,
                } => {
                    crate::state::event_component_creation::validate(
                        state,
                        object,
                        *definition,
                        components,
                        arrangement,
                    )?;
                    let mut resolved = Vec::with_capacity(components.len());
                    for component in components.iter() {
                        let value = state
                            .components
                            .get(*component)
                            .ok_or(EventApplyError::UnknownComponent)?;
                        let (game, player) = state
                            .outside_component_pool(object.game, *component)
                            .ok_or(EventApplyError::Precondition)?;
                        if value.current_object.is_some() {
                            return Err(EventApplyError::Precondition);
                        }
                        resolved.push((*component, game, player));
                    }
                    resolved
                }
                crate::state::CardSubstrate::Token { .. }
                | crate::state::CardSubstrate::Virtual { .. }
                | crate::state::CardSubstrate::Opaque { .. } => Vec::new(),
            },
            crate::state::Representation::Ability { .. }
            | crate::state::Representation::InherentAbility(_)
            | crate::state::Representation::Emblem { .. } => Vec::new(),
        })
    }
}
