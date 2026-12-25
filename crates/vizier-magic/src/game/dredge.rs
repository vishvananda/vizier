//! Dredge is a Magic graveyard keyword; movement and draw sequencing use the
//! shared transition/draw procedures reached by the ordinary boundary plan.
use vizier_content_magic::{ProgramId, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};

use super::command::InitialMutation;
use super::in_flight::RuleReplacementSelection;
use super::query::RulesQuery;
use super::{EngineFault, MagicEngine, PendingReplacementOption, ReplacementChoiceKind};
use crate::state::{ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind};

pub(super) fn requires_evaluator(engine: &MagicEngine, program: &vizier_rules::Program) -> bool {
    in_pack(engine)
        && program
            .required_capabilities
            .contains(&vizier_rules::Capability::DrawProposal)
}

type Offer = (ObjectId, ProgramId, u32);

/// Whether each draw of this game can ask its player, for dredge or for a
/// draw rule, so that the evaluator stages one draw at a time.
pub(super) fn in_pack(engine: &MagicEngine) -> bool {
    engine.pack.has_replaceable_draws()
}

/// Dredge offers reveal no hidden cards: their sources are public graveyard
/// objects, and the library size used for eligibility is public.
pub(super) fn public_choice(
    engine: &MagicEngine,
    player: PlayerId,
    options: &[PendingReplacementOption],
) -> bool {
    let graveyard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(player)));
    options.iter().any(|option| {
        option
            .source
            .is_some_and(|source| graveyard.contains(&source))
    })
}

pub(super) fn public_wait(graph: &crate::SemanticReferenceGraph) -> bool {
    graph
        .pending_draw_replacement
        .as_ref()
        .is_some_and(|pending| {
            pending.draw_player == pending.decision_player
                && pending.options.iter().any(|source| {
                    graph
                        .zones
                        .iter()
                        .any(|zone| zone.cards.iter().any(|card| card.handle == *source))
                })
        })
}

/// What the earlier draws of one request already take: cards from the top of
/// the library, and dredged cards from the graveyard.
#[derive(Clone, Copy)]
pub(super) struct Taken<'a> {
    pub consumed: usize,
    pub dredged: &'a [ObjectId],
}

fn offers(
    query: RulesQuery<'_>,
    player: PlayerId,
    taken: Taken<'_>,
) -> Result<Vec<Offer>, EngineFault> {
    let library_count = query
        .objects_in(query.location(ZoneKind::Library, Some(player)))
        .len()
        .saturating_sub(taken.consumed);
    let mut offers = Vec::new();
    for source in query.objects_in(query.location(ZoneKind::Graveyard, Some(player))) {
        if taken.dredged.contains(source) {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        for ability in current
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
        {
            if !ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Graveyard)
            {
                continue;
            }
            for (program, restriction) in query.pack.ability_static_restrictions(ability) {
                if let StaticRestriction::Dredge { count } = restriction
                    && usize::try_from(*count).is_ok_and(|count| count <= library_count)
                {
                    offers.push((*source, program, *count));
                }
            }
        }
    }
    offers.sort_unstable();
    Ok(offers)
}

pub(super) fn append_options(
    query: RulesQuery<'_>,
    player: PlayerId,
    taken: Taken<'_>,
    options: &mut Vec<PendingReplacementOption>,
) -> Result<(), EngineFault> {
    for (source, _, _) in offers(query, player, taken)? {
        let id = u32::try_from(options.len())
            .ok()
            .and_then(|n| n.checked_add(1))
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        options.push(PendingReplacementOption {
            id,
            kind: ReplacementChoiceKind::SkipDraw,
            source: Some(source),
            effect: None,
        });
    }
    Ok(())
}

pub(super) fn selected_program(
    engine: &MagicEngine,
    option: PendingReplacementOption,
) -> Result<Option<ProgramId>, EngineFault> {
    let query = engine.rules_query();
    let Some(source) = option.source else {
        return Ok(None);
    };
    let Some(owner) = query.owner(source) else {
        return Ok(None);
    };
    let graveyard = query.objects_in(query.location(ZoneKind::Graveyard, Some(owner)));
    if option.kind != ReplacementChoiceKind::SkipDraw || !graveyard.contains(&source) {
        return Ok(None);
    }
    let Some(super::in_flight::InFlightStage::ReplacementChoice { options, .. }) =
        engine.in_flight.as_ref().map(|cursor| &cursor.stage)
    else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let index = options
        .iter()
        .filter(|offered| offered.source == Some(source))
        .position(|offered| *offered == option)
        .ok_or(EngineFault::InvalidInFlightSource)?;
    // The option was offered, so no earlier draw of the request took its card.
    let none = Taken {
        consumed: 0,
        dredged: &[],
    };
    Ok(offers(query, owner, none)?
        .into_iter()
        .filter(|(candidate, _, _)| *candidate == source)
        .nth(index)
        .map(|(_, program, _)| program))
}

/// The dredged card and its number, when the answer is a dredge.
pub(super) fn selected(
    engine: &MagicEngine,
    selection: &RuleReplacementSelection,
) -> Result<Option<(ObjectId, u32)>, EngineFault> {
    let Some(StaticRestriction::Dredge { count }) = selection
        .applied_program
        .and_then(|program| engine.pack.static_restriction(program))
    else {
        return Ok(None);
    };
    let source = selection
        .selected
        .and_then(|option| option.source)
        .ok_or(EngineFault::InvalidInFlightSource)?;
    Ok(Some((source, *count)))
}

pub(super) fn mutations(
    query: RulesQuery<'_>,
    player: PlayerId,
    source: ObjectId,
    count: u32,
    consumed: usize,
) -> Result<Vec<InitialMutation>, EngineFault> {
    let library = query.objects_in(query.location(ZoneKind::Library, Some(player)));
    let count = usize::try_from(count).map_err(|_| EngineFault::DrawCountOverflow)?;
    if library.len().saturating_sub(consumed) < count
        || !query
            .objects_in(query.location(ZoneKind::Graveyard, Some(player)))
            .contains(&source)
    {
        return Err(EngineFault::InvalidInFlightSource);
    }
    let milled = crate::game::counted_replacement::milled_cards(query, player, count)?;
    let mill = library
        .iter()
        .rev()
        .skip(consumed)
        .take(milled)
        .map(|card| {
            ZoneChangeRequest::move_to(
                *card,
                query.active_game().id,
                query.location(ZoneKind::Graveyard, Some(player)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
        })
        .collect();
    let recover = ZoneChangeRequest::move_to(
        source,
        query.active_game().id,
        query.location(ZoneKind::Hand, Some(player)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let mut mutations = Vec::new();
    if count != 0 {
        mutations.push(InitialMutation::ZoneChanges(mill));
    }
    mutations.push(InitialMutation::ZoneChanges(vec![recover]));
    Ok(mutations)
}
