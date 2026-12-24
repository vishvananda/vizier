//! Enact graveyard exile before choosing the counters for a pending entry.

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::super::command::{BoundaryPlan, ResolutionDecision, faulted};
use super::super::in_flight::{InFlightStage, InFlightSubject};
use super::super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ObjectReference, ObjectRole, RulesSource, StackChoices, ZoneKind};

pub(super) fn start(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    player: PlayerId,
    selected: Vec<ObjectId>,
) -> MagicOutcome {
    let source = RulesSource::Object(ObjectReference::Live(object));
    let plan = BoundaryPlan {
        before: vec![super::super::resolve::start_resolving(engine, object)],
        zone_change_batches: vec![
            super::super::permanent_resolution::entry_exile_moves(
                engine,
                object,
                selected.iter().copied(),
            )
            .collect(),
        ],
        ..BoundaryPlan::default()
    };
    let (state, events) =
        match engine.preview_boundary_prefix_events(meta, source.clone(), plan.clone()) {
            Ok(result) => result,
            Err(error) => return faulted(error),
        };
    let query = engine.query_environment().query(&state);
    let exile = query.location(ZoneKind::Exile, None);
    let mut choices = StackChoices::default();
    for (transition, arrival) in
        crate::game::zone_move::committed_arrivals(&events, &selected, exile)
    {
        choices.ordered_objects.extend([
            ObjectReference::LastKnown(transition.last_known.id),
            ObjectReference::Live(arrival.object.id),
        ]);
    }
    if choices.ordered_objects.len() != selected.len() * 2 {
        return engine.commit_entry_to_owner_graveyard(meta, object, selected);
    }
    let Some(count) = count(query, player, selected.len(), &choices) else {
        return faulted(EngineFault::InvalidResolutionEffect);
    };
    if count == 0 {
        return engine.commit_permanent_entry_with_exile(
            meta,
            object,
            player,
            Vec::new(),
            super::stored_copy(engine, object),
            super::super::permanent_resolution::EntryExileResolution {
                exiled: selected,
                ..Default::default()
            },
        );
    }
    let outcome = engine.commit_resolution_pause(
        meta,
        source,
        plan,
        ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(object),
            player,
            stage: InFlightStage::Variables {
                variables: super::counter_variables(count),
                choices,
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: crate::game::command::ResolutionAnswers::default(),
        },
    );
    if matches!(outcome, MagicOutcome::Committed(_)) {
        MagicOutcome::SuspendedVariables(
            engine
                .pending_variable_decision()
                .expect("committed counter decision"),
        )
    } else {
        outcome
    }
}

pub(super) fn count(
    query: super::super::query::RulesQuery<'_>,
    player: PlayerId,
    expected_arrivals: usize,
    choices: &StackChoices,
) -> Option<u32> {
    let mut original = choices.clone();
    original.ordered_objects.clear();
    if original != StackChoices::default()
        || choices.ordered_objects.len() != expected_arrivals.checked_mul(2)?
    {
        return None;
    }
    let graveyard = query.location(ZoneKind::Graveyard, Some(player));
    let exile = query.location(ZoneKind::Exile, None);
    let creature = query.pack.creature_type()?;
    let mut seen = BTreeSet::new();
    let mut count: u32 = 0;
    for pair in choices.ordered_objects.as_chunks::<2>().0 {
        let [
            ObjectReference::LastKnown(before),
            ObjectReference::Live(after),
        ] = pair
        else {
            return None;
        };
        let known = query.last_known(*before)?;
        let before = &known.object;
        let after = query.object(*after)?;
        if before.location != graveyard
            || after.location != exile
            || !matches!(&before.role, ObjectRole::ZoneCard)
            || !matches!(&after.role, ObjectRole::ZoneCard)
            || !known
                .characteristics
                .type_line
                .card_types
                .contains(&creature)
            || after.provenance.prior_object != Some(before.id)
            || after.provenance.lineage != before.provenance.lineage
            || !seen.insert(after.id)
        {
            return None;
        }
        if query
            .object_has_permanent_type(after.id, vizier_content_magic::PermanentType::Creature)
            .ok()?
        {
            count = count.checked_add(1)?;
        }
    }
    Some(count)
}
