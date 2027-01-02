//! Bind a public search result before privately ordering its placement.
use vizier_content_magic::ResolutionObjectChoiceDefinition;
use vizier_core::{ObjectId, PlayerId};

use crate::game::command::faulted;
use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::in_flight::ObjectGroupChoiceSpec;
use crate::game::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
};
use crate::state::{ObjectReference, RulesSource, StackChoices, TargetRef, ZoneKind};

use super::{Subject, current_choice, selects_from_library};

pub(super) fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    subject: Subject<'_>,
    choice: &ResolutionObjectChoiceDefinition,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    if engine.active_flow().stack.live_resolving() != Some(object) {
        return None;
    }
    let query = engine.rules_query();
    let library = query.location(ZoneKind::Library, Some(subject.controller()));
    let mut candidates = subject
        .choices()
        .ordered_objects
        .iter()
        .map(|reference| {
            let ObjectReference::Live(card) = reference else {
                return None;
            };
            (query.object(*card)?.location == library
                && crate::game::query::predicate_matches(
                    query,
                    &choice.predicate,
                    subject.controller(),
                    None,
                    &TargetRef::Object(*card),
                ))
            .then_some(*card)
        })
        .collect::<Option<Vec<_>>>()?;
    let count = u16::try_from(candidates.len()).ok()?;
    if !(2..=choice.maximum).contains(&count) {
        return None;
    }
    crate::game::library_search::sort_inspected_candidates(query, &mut candidates);
    if candidates.windows(2).any(|pair| pair[0] == pair[1]) {
        return None;
    }
    Some((
        subject.controller(),
        ObjectGroupChoiceSpec {
            source: Some(object),
            kind: ObjectGroupChoiceKind::LibrarySelection,
            minimum: u32::from(count),
            maximum: u32::from(count),
            ordered: true,
            candidates,
        },
    ))
}

pub(in crate::game) fn begin_pending(engine: &mut MagicEngine, meta: MagicCommandMeta) -> bool {
    if engine.in_flight.is_some() {
        return false;
    }
    let Some(object) = engine.active_flow().stack.live_resolving() else {
        return false;
    };
    if !selects_from_library(engine, object) {
        return false;
    }
    let Some((player, spec)) = current_choice(engine, object).filter(|(_, spec)| spec.ordered)
    else {
        return false;
    };
    let Some((subject, _)) = Subject::load(engine, object) else {
        return false;
    };
    let cursor_subject = subject.cursor_subject(object);
    let _ = crate::game::in_flight::suspend_object_group_choice(
        engine,
        meta,
        player,
        cursor_subject,
        spec,
    );
    engine.in_flight.is_some()
}

pub(in crate::game) fn pending_order(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.active_flow().stack.live_resolving() == Some(object)
        && selects_from_library(engine, object)
        && current_choice(engine, object).is_some_and(|(_, spec)| spec.ordered)
}

pub(super) fn ends_with_placement(effects: &[ProgramEffect]) -> bool {
    matches!(
        effects.last(),
        Some(ProgramEffect::CoreAction(CoreActionEffect::ReorderLibrary(
            _
        )))
    )
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    subject: Subject<'_>,
    choices: StackChoices,
    mut effects: Vec<ProgramEffect>,
    searched: Option<crate::state::MagicEventKind>,
) -> MagicOutcome {
    let Some(placement @ ProgramEffect::CoreAction(CoreActionEffect::ReorderLibrary(_))) =
        effects.pop()
    else {
        return faulted(EngineFault::InvalidResolutionEffect);
    };
    if !subject.choices().ordered_objects.is_empty() {
        return subject.finish(engine, meta, object, choices, vec![placement], searched);
    }
    let plan = match subject.plan_prefix(engine, object, choices, effects, searched) {
        Ok(plan) => plan,
        Err(error) => return faulted(error),
    };
    engine.in_flight = None;
    engine.commit_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(object)),
        plan,
    )
}
