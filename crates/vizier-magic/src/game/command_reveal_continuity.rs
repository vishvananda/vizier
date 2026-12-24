//! Preserve only knowledge created by an explicit reveal before an actual move.
use std::collections::{BTreeMap, HashMap, HashSet};

use super::{
    BoundaryContext, CauseRef, CommittedEvent, EngineFault, EventTransaction, InitialMutation,
};
use crate::game::query_environment::RulesEnvironment;
use crate::state::{KnowledgeMask, MagicEventKind, MagicState, RulesSource, ZoneKind};
use vizier_core::{ObjectId, PlayerId};

fn key(event: &MagicEventKind) -> Option<(u32, u64)> {
    let MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. } = event else {
        return None;
    };
    Some((viewer.0, grants.first()?.id.0))
}

/// Keep the typed reveal batches separate from ordinary grants, even when a
/// private look happened in the same command. Ambiguous duplicate grant IDs
/// retain their ordinary behavior rather than carrying identity forward.
pub(super) struct Batches {
    batches: HashMap<(u32, u64), Vec<MagicEventKind>>,
}

impl Batches {
    pub(super) fn new(batches: Vec<Vec<MagicEventKind>>, groups: [&[MagicEventKind]; 4]) -> Self {
        if batches.is_empty() {
            return Self {
                batches: HashMap::new(),
            };
        }
        let mut counts = HashMap::<(u32, u64), usize>::new();
        for event in groups.into_iter().flatten() {
            if let Some(key) = key(event) {
                *counts.entry(key).or_default() += 1;
            }
        }
        let mut distinct = HashMap::new();
        for batch in batches {
            if let Some(key) = batch.first().and_then(key)
                && counts.get(&key) == Some(&1)
            {
                distinct.insert(key, batch);
            }
        }
        Self { batches: distinct }
    }

    pub(super) fn append(
        &mut self,
        initial: &mut Vec<InitialMutation>,
        events: Vec<MagicEventKind>,
    ) {
        if self.batches.is_empty() {
            if !events.is_empty() {
                initial.push(InitialMutation::Events(events));
            }
            return;
        }
        let mut ordinary = Vec::new();
        let mut i = 0;
        while i < events.len() {
            let batch = key(&events[i]).and_then(|key| self.batches.get(&key));
            if let Some(batch) = batch
                && events.get(i..i + batch.len()) == Some(batch.as_slice())
            {
                if !ordinary.is_empty() {
                    initial.push(InitialMutation::Events(std::mem::take(&mut ordinary)));
                }
                initial.push(InitialMutation::RevealKnowledge(batch.clone()));
                i += batch.len();
            } else {
                ordinary.push(events[i].clone());
                i += 1;
            }
        }
        if !ordinary.is_empty() {
            initial.push(InitialMutation::Events(ordinary));
        }
    }
}

#[derive(Clone)]
pub(super) struct Disclosure {
    viewer: PlayerId,
    object: ObjectId,
    facts: KnowledgeMask,
}

pub(super) fn record(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    pending: &mut Vec<Disclosure>,
    events: &[MagicEventKind],
) -> Result<(), EngineFault> {
    let query = queries.query(state);
    let libraries = query
        .participating_players()
        .into_iter()
        .filter_map(|player| query.optional_location(ZoneKind::Library, Some(player)))
        .collect::<HashSet<_>>();
    for event in events {
        let MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. } = event else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        for grant in grants {
            let Some(object) = query.object(grant.object) else {
                continue;
            };
            if libraries.contains(&object.location)
                && grant.facts.contains(KnowledgeMask::DEFINITION)
                && grant.duration == crate::state::Duration::Permanent
            {
                pending.push(Disclosure {
                    viewer: *viewer,
                    object: grant.object,
                    facts: grant.facts,
                });
            }
        }
    }
    Ok(())
}

/// Rules 400.7 and 701.20a: transfer only an observer's fresh revelation to
/// the one actual hand successor. A prevented or redirected move grants none.
pub(super) fn follow(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    staged: &mut Vec<CommittedEvent>,
    disclosed: &[Disclosure],
) -> Result<(), EngineFault> {
    if disclosed.is_empty() {
        return Ok(());
    }
    let query = context.queries.query(transaction.state());
    let mut targets = BTreeMap::<(PlayerId, KnowledgeMask), Vec<ObjectId>>::new();
    let hands = query
        .participating_players()
        .into_iter()
        .filter_map(|player| query.optional_location(ZoneKind::Hand, Some(player)))
        .collect::<HashSet<_>>();
    let mut by_object = HashMap::<ObjectId, Vec<&Disclosure>>::new();
    for fact in disclosed {
        by_object.entry(fact.object).or_default().push(fact);
    }
    // A simultaneous arrival of other cards can conceal which new handle is
    // the revealed one. Admit only an unambiguous arrival in that hand.
    let mut arrivals = HashMap::new();
    for event in staged.iter() {
        if let MagicEventKind::ZoneChanged(batch) = &event.kind {
            for successor in batch
                .transitions
                .iter()
                .flat_map(|transition| &transition.successors)
            {
                if hands.contains(&successor.object.location) {
                    *arrivals.entry(successor.object.location).or_insert(0_usize) += 1;
                }
            }
        }
    }
    for event in staged.iter() {
        let MagicEventKind::ZoneChanged(batch) = &event.kind else {
            continue;
        };
        for transition in &batch.transitions {
            let [successor] = transition.successors.as_slice() else {
                continue;
            };
            if arrivals.get(&successor.object.location) != Some(&1) {
                continue;
            }
            for fact in by_object.get(&transition.old_object).into_iter().flatten() {
                let facts = KnowledgeMask(
                    fact.facts.0
                        & (KnowledgeMask::EXISTENCE.0
                            | KnowledgeMask::DEFINITION.0
                            | KnowledgeMask::FACE.0),
                );
                targets
                    .entry((fact.viewer, facts))
                    .or_default()
                    .push(successor.object.id);
            }
        }
    }
    if targets.is_empty() {
        return Ok(());
    }
    let source = RulesSource::Rule(crate::state::RuleTag(701_020));
    let mutations = crate::game::knowledge::disclosed_successors(query, &source, &targets)?;
    if mutations.is_empty() {
        return Ok(());
    }
    let last = staged
        .last()
        .ok_or(EngineFault::EmptyEventTransaction)?
        .sequence;
    staged.extend(super::stage_boundary_events(
        transaction,
        context,
        CauseRef::Event(last),
        Some(last),
        mutations,
    )?);
    Ok(())
}
