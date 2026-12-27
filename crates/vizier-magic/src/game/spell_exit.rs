//! CR 608.2n: an instruction of a resolving instant or sorcery can move that
//! spell. The program names the move, and the finisher of the spell applies it.
//! A spell that is countered, or whose targets are all illegal, does not
//! resolve, so neither function applies to it.

use std::collections::BTreeMap;

use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::{ResolvingSpellExit, SpellExitZone, resolving_spell_exit};

use super::EngineFault;
use super::command::{InitialMutation, InitialPlan};
use super::query::RulesQuery;
use crate::state::{
    CastMethod, LibraryEdge, LibraryEdit, LibraryPlacementEvidence, LibraryPlacementOrder,
    MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, RulesSource, SpellState,
    ZoneChangeRequest, ZoneDestination, ZoneKind,
};

fn exit(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Result<Option<(ResolvingSpellExit, &SpellState)>, EngineFault> {
    let Some(spell) = query.stack_spell(object) else {
        return Ok(None);
    };
    let Some(program) = query.pack.catalog().program(spell.program) else {
        return Ok(None);
    };
    let printed = resolving_spell_exit(program).map_err(|_| EngineFault::ProgramEvaluation)?;
    // CR 720.3d: an Omen spell that resolves is shuffled in, as a spell that
    // says so in its own text.
    let omen = super::adventure_layout::is_omen_spell(query, object)
        .then_some(ResolvingSpellExit::LibraryShuffle);
    Ok(printed.or(omen).map(|exit| (exit, spell)))
}

/// The move that replaces the graveyard move of a resolved spell, if its own
/// instructions name one.
pub(super) fn resolved_move(
    query: RulesQuery<'_>,
    object: ObjectId,
    owner: PlayerId,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let Some((exit, spell)) = exit(query, object)? else {
        return Ok(None);
    };
    let ordinary = super::zone_move::spell_after_stack(query, object, owner)?;
    // CR 707.10a: a copy ceases to exist. It never becomes a card.
    if matches!(ordinary.destination, ZoneDestination::Retire) {
        return Ok(Some(ordinary));
    }
    // CR 702.34a: a spell cast with flashback is exiled instead of going
    // anywhere else.
    let flashback = spell.cast_via == CastMethod::Alternative(super::flashback::FLASHBACK_CAST);
    let (zone, placement, arrival) = match exit {
        ResolvingSpellExit::Exile { counters, kind } => (
            ZoneKind::Exile,
            RegionPlacement::Top,
            Some((kind, counters)),
        ),
        ResolvingSpellExit::LibraryBottom | ResolvingSpellExit::LibraryShuffle => {
            if flashback {
                (ZoneKind::Exile, RegionPlacement::Top, None)
            } else {
                (ZoneKind::Library, RegionPlacement::Bottom, None)
            }
        }
    };
    let owned_by = (zone == ZoneKind::Library).then_some(owner);
    let mut request = ZoneChangeRequest::move_to(
        object,
        query.address().game,
        query.location(zone, owned_by),
        placement,
        ObjectRole::ZoneCard,
    );
    if let Some((kind, count)) = arrival
        && count > 0
    {
        request = request.with_counters(BTreeMap::from([(
            super::counter_kind::kind_id(kind),
            CheckedI64::new(i64::from(count)),
        )]));
    }
    // The bottom position is public. A shuffle hides it.
    if exit == ResolvingSpellExit::LibraryBottom && zone == ZoneKind::Library {
        request = request.with_library_placement(LibraryPlacementEvidence {
            edge: LibraryEdge::Bottom,
            order: LibraryPlacementOrder::Public,
        });
    }
    Ok(Some(request))
}

/// The move of the resolving spell that one of its branches instructs. A copy
/// ceases to exist as it finishes, and flashback sends the card to exile
/// (rule 702.34a).
pub(super) fn instructed_move(
    query: RulesQuery<'_>,
    spell: &ObjectReference,
    destination: SpellExitZone,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let ObjectReference::Live(object) = spell else {
        return Ok(None);
    };
    let Some(state) = query.stack_spell(*object) else {
        return Ok(None);
    };
    let owner = query.owner(*object).ok_or(EngineFault::SpellOwner)?;
    let ordinary = super::zone_move::spell_after_stack(query, *object, owner)?;
    if matches!(ordinary.destination, ZoneDestination::Retire) {
        return Ok(None);
    }
    let flashback = state.cast_via == CastMethod::Alternative(super::flashback::FLASHBACK_CAST);
    let zone = match destination {
        _ if flashback => ZoneKind::Exile,
        SpellExitZone::OwnersHand => ZoneKind::Hand,
        SpellExitZone::Exile => ZoneKind::Exile,
        SpellExitZone::LibraryBottom => ZoneKind::Library,
    };
    let owned_by = (zone != ZoneKind::Exile).then_some(owner);
    let placement = if zone == ZoneKind::Library {
        RegionPlacement::Bottom
    } else {
        RegionPlacement::Top
    };
    let request = ZoneChangeRequest::move_to(
        *object,
        query.address().game,
        query.location(zone, owned_by),
        placement,
        ObjectRole::ZoneCard,
    );
    Ok(Some(if zone == ZoneKind::Library {
        request.with_library_placement(LibraryPlacementEvidence {
            edge: LibraryEdge::Bottom,
            order: LibraryPlacementOrder::Public,
        })
    } else {
        request
    }))
}

/// A spell that one of its instructions moved has no later move. The finisher
/// plans one before it reads the effects, so the second move is removed here.
/// The work is linear in the mutations of the plan.
pub(super) fn keep_first_departure(source: &RulesSource, plan: &mut InitialPlan) {
    let RulesSource::Object(ObjectReference::Live(object)) = source else {
        return;
    };
    let mut departed = false;
    for mutation in &mut plan.mutations {
        if let InitialMutation::ZoneChanges(requests) = mutation {
            requests.retain(|request| {
                request.object != *object || !std::mem::replace(&mut departed, true)
            });
        }
    }
    plan.mutations.retain(|mutation| {
        !matches!(mutation, InitialMutation::ZoneChanges(requests) if requests.is_empty())
    });
}

/// Shuffle the owner's library after the move that finishes the resolution of a
/// spell that shuffles itself in. A copy, or a card that flashback exiles, is
/// still followed by the shuffle (CR 701.24c). The work is linear in the
/// mutations of the plan.
pub(super) fn add_shuffle(
    query: RulesQuery<'_>,
    source: &RulesSource,
    plan: &mut InitialPlan,
) -> Result<(), EngineFault> {
    let RulesSource::Object(ObjectReference::Live(object)) = source else {
        return Ok(());
    };
    let finishes = plan.mutations.iter().any(|mutation| {
        if let InitialMutation::Events(events) = mutation {
            events.iter().any(|event| {
                matches!(
                    event,
                    MagicEventKind::StackResolvingChanged { before: Some(before), after: None, .. }
                        if before == object
                )
            })
        } else {
            false
        }
    });
    if !finishes
        || !matches!(
            exit(query, *object)?,
            Some((ResolvingSpellExit::LibraryShuffle, _))
        )
    {
        return Ok(());
    }
    let owner = query.owner(*object).ok_or(EngineFault::SpellOwner)?;
    let shuffle = LibraryEdit::shuffle(owner);
    let departure = plan.mutations.iter().position(|mutation| {
        if let InitialMutation::ZoneChanges(requests) = mutation {
            requests.iter().any(|request| request.object == *object)
        } else {
            false
        }
    });
    // An earlier instruction of the spell can shuffle the same library: "then
    // shuffle" and the spell's own shuffle are two. Only a shuffle that already
    // follows the departure is this one.
    if let Some(position) = departure
        && !matches!(
            plan.mutations.get(position + 1),
            Some(InitialMutation::Library(edit)) if *edit == shuffle
        )
    {
        plan.mutations
            .insert(position + 1, InitialMutation::Library(shuffle));
    }
    Ok(())
}
