//! A card becomes its specialized version of a color, or unspecializes.
//!
//! No rule of the Comprehensive Rules covers this digital procedure. A token
//! and a copy are no cards, so they do not change. A pack without the family
//! of the card supplies no version. Work: the physical cards of one object.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityKind, AbilityTrait, AbilityZone, TriggerEventKind};
use vizier_core::{EventSeq, ObjectId};

use super::EngineFault;
use super::evaluator::RuntimeQueries;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use crate::state::{
    CardSpecialization, GameInstanceStatus, MagicEventKind, MagicState, ObjectReference,
    ObjectRole, TargetRef, ZoneKind,
};

/// `color` is an index of [`vizier_content_magic::SPECIALIZE_COLORS`], or `-1`
/// to unspecialize.
pub(super) fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    color: i64,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let object = super::object_target(target)?;
    let version = if color == -1 {
        None
    } else {
        Some(
            usize::try_from(color)
                .ok()
                .filter(|color| *color < vizier_content_magic::SPECIALIZE_COLORS.len())
                .ok_or(EngineFault::InvalidResolutionEffect)?,
        )
    };
    let Some(card) = query
        .object(object)
        .and_then(|state| state.representation.card_like())
    else {
        return Ok(());
    };
    let catalog = query.pack.catalog();
    for component in card.components() {
        let Some(before) = query.component_definition(*component) else {
            continue;
        };
        let Some(family) = catalog.specialize_family(before) else {
            continue;
        };
        // Only the base card specializes, and only a version returns to it.
        let after = match version {
            Some(color) if before == family.base => family.versions[color],
            None if before != family.base => family.base,
            Some(_) | None => continue,
        };
        let face = |definition| {
            catalog
                .card(definition)
                .map(|card| card.default_face)
                .ok_or(EngineFault::InvalidResolutionEffect)
        };
        mutations.push(MagicEventKind::CardSpecialized(CardSpecialization {
            object,
            component: *component,
            definitions: [before, after],
            faces: [face(before)?, face(after)?],
        }));
        break;
    }
    Ok(())
}

/// "When this creature specializes": the abilities that the new version has,
/// on the battlefield or in its owner's graveyard. Unspecializing is another
/// event, which no ability watches.
pub(super) fn collect(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    change: CardSpecialization,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let address = state.active_flow_address();
    let context = state
        .flow_context(address)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    if !matches!(context.instance().status, GameInstanceStatus::Running) {
        return Ok(());
    }
    let query = queries
        .for_flow(state, context.address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let object = change.object;
    let Some(source) = query.object(object) else {
        return Ok(());
    };
    if query
        .pack
        .catalog()
        .specialize_family(change.definitions[1])
        .is_none_or(|family| family.base == change.definitions[1])
        || source
            .representation
            .card_like()
            .is_none_or(|card| card.face.face_down.is_some())
    {
        return Ok(());
    }
    let on_battlefield = matches!(&source.role,
        ObjectRole::Permanent(permanent) if !permanent.phased_out);
    let in_graveyard = query
        .object_owner(&ObjectReference::Live(object))
        .and_then(|owner| query.optional_location(ZoneKind::Graveyard, Some(owner)))
        == Some(source.location);
    let zone = if on_battlefield {
        AbilityZone::Battlefield
    } else if in_graveyard {
        AbilityZone::Graveyard
    } else {
        return Ok(());
    };
    collect_own(
        &query,
        (object, zone),
        TriggerEventKind::Specializes,
        caused_by,
        output,
    )
}

/// The abilities of the object that watch this event of the object itself
/// and function in this zone.
pub(super) fn collect_own(
    query: &RulesQuery<'_>,
    (object, zone): (ObjectId, AbilityZone),
    event: TriggerEventKind,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let characteristics = query
        .current_characteristics_shared(object)
        .map_err(|_| EngineFault::Characteristics)?;
    let controller = characteristics
        .controller
        .or_else(|| query.object_owner(&ObjectReference::Live(object)))
        .ok_or(EngineFault::CreatureOwner)?;
    for ability in query
        .ability_instances(object, &characteristics.abilities, |ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.observes(event))
        })
        .map_err(|_| EngineFault::Characteristics)?
    {
        if ability.kind != AbilityKind::Triggered
            || !ability.traits.contains(&AbilityTrait::TriggeredAbility)
            || ability.programs.resolution.is_none()
            || !ability.active_zones.zones.contains(&zone)
        {
            continue;
        }
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::Live(object),
            controller,
            caused_by,
            captured: Vec::new(),
        });
    }
    Ok(())
}
