//! Fixed-name conjures add known inventory without revealing a concealed slot.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

use super::simulation_actions::Context;
use super::{
    SemanticNamedConjureKnowledge as Knowledge, SemanticNamedConjuredCard as Fact,
    SemanticReferenceGraph, SimulationError,
};
use crate::state::{CardSubstrate, VirtualObjectKind};
use crate::{AnalysisHandle, CardPack, MagicEngine};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
    graph: &SemanticReferenceGraph,
) -> Result<Vec<Fact>, SimulationError> {
    let objects = engine
        .state
        .named_conjured_in(
            engine.state.active_game_id(),
            crate::MAX_ENUMERATED_OBJECT_CANDIDATES,
        )
        .ok_or(SimulationError::WorkBudget)?;
    if objects.is_empty() {
        return Ok(Vec::new());
    }
    let public = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
        .filter_map(|row| {
            let card = row.representation.known()?;
            matches!(
                card.substrate,
                CardSubstrate::Virtual {
                    kind: VirtualObjectKind::Conjured,
                    ..
                }
            )
            .then_some(row.handle)
        })
        .collect::<BTreeSet<_>>();
    let private = private_rows(graph);
    let mut visible = Vec::new();
    let mut anonymous = BTreeMap::<_, u32>::new();
    for id in objects {
        let object = engine
            .rules_query()
            .object(id)
            .ok_or(SimulationError::InvalidObservation)?;
        let Some(CardSubstrate::Virtual {
            definition,
            owner,
            kind: VirtualObjectKind::Conjured,
            ..
        }) = object
            .representation
            .card_like()
            .map(|card| &card.substrate)
        else {
            return Err(SimulationError::InvalidObservation);
        };
        let handle = context.bound_object(id).ok();
        if handle.is_some_and(|handle| public.contains(&handle)) {
            continue;
        }
        if let Some(handle) =
            handle.filter(|handle| private.get(handle) == Some(&(*owner, *definition)))
        {
            visible.push(Fact {
                owner: *owner,
                definition: *definition,
                knowledge: Knowledge::Visible(handle),
            });
            continue;
        }
        // Each admitted native creation names its owner and definition in an
        // unconditional public action. Concealed moves only permute that
        // inventory. The marker index avoids a scan of the physical cards.
        *anonymous.entry((*owner, *definition)).or_default() += 1;
    }
    visible.extend(
        anonymous
            .into_iter()
            .map(|((owner, definition), count)| Fact {
                owner,
                definition,
                knowledge: Knowledge::Anonymous(NonZeroU32::new(count).expect("positive count")),
            }),
    );
    visible.sort_unstable();
    validate(&engine.pack, graph, &visible)?;
    Ok(visible)
}

pub(super) fn validate(
    pack: &CardPack,
    graph: &SemanticReferenceGraph,
    facts: &[Fact],
) -> Result<(), SimulationError> {
    if facts.is_empty() {
        return Ok(());
    }
    if facts.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    let private = private_rows(graph);
    let mut bound = BTreeSet::new();
    let mut anonymous = BTreeSet::new();
    let mut count = 0_u64;
    for fact in facts {
        let conjurable = pack.catalog().can_conjure_named(fact.definition)
            || pack.conjures_duplicates() && pack.catalog().card(fact.definition).is_some();
        if !conjurable || !graph.players.iter().any(|player| player.id == fact.owner) {
            return Err(SimulationError::InvalidObservation);
        }
        count += match fact.knowledge {
            Knowledge::Visible(handle) => {
                if private.get(&handle) != Some(&(fact.owner, fact.definition))
                    || !bound.insert(handle)
                {
                    return Err(SimulationError::InvalidObservation);
                }
                1
            }
            Knowledge::Anonymous(copies) => {
                if !anonymous.insert((fact.owner, fact.definition)) {
                    return Err(SimulationError::InvalidObservation);
                }
                u64::from(copies.get())
            }
        };
    }
    if count > crate::MAX_ENUMERATED_OBJECT_CANDIDATES as u64 {
        return Err(SimulationError::WorkBudget);
    }
    if !facts.windows(2).all(|pair| pair[0] < pair[1]) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

fn private_rows(graph: &SemanticReferenceGraph) -> BTreeMap<AnalysisHandle, (PlayerId, CardDefId)> {
    graph
        .recipient_hand
        .iter()
        .map(|row| (row.handle, (graph.viewer, row.definition)))
        .chain(
            graph
                .visible_other_hands
                .iter()
                .map(|row| (row.handle, (row.owner, row.definition))),
        )
        .chain(library_rows(graph).map(|row| (row.handle, (row.owner, row.definition))))
        .collect()
}

pub(super) fn library_rows(
    graph: &SemanticReferenceGraph,
) -> impl Iterator<Item = &super::SemanticRevealedDrawCard> {
    graph
        .visible_library
        .iter()
        .chain(&graph.revealed_draw)
        .chain(&graph.prior_revealed_draws)
}

pub(super) fn count(fact: &Fact) -> u32 {
    match fact.knowledge {
        Knowledge::Visible(_) => 1,
        Knowledge::Anonymous(count) => count.get(),
    }
}
