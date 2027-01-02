//! One copy of a spell or ability for each player or object that it could
//! target, or for each one that the effect names (rules 707.10d and 707.10e).
//!
//! Every target of a copy is its one new target. A player or object that is
//! not legal for each target of the original gets no copy. The controller of
//! the copies chooses the order in which they are put on the stack.
//!
//! Work: linear in the legal targets of the original and in the named ones,
//! for each of its target groups.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_content_magic::TokenDefId;
use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::copy_spell::{CopyPayload, commit, offered_targets};
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTargetGroup, Target,
    actions::target_reference,
};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, StackChoices, TargetRef,
};

/// The operands of the effect.
#[derive(Clone, Copy)]
pub(super) struct Request<'a> {
    pub source: &'a ObjectReference,
    pub copier: PlayerId,
    /// The named recipients. Absent, every player and permanent that the
    /// original could target, other than its targets.
    pub named: Option<&'a [ObjectReference]>,
    pub exceptions: Option<TokenDefId>,
}

struct EachContext {
    copier: PlayerId,
    payload: Option<CopyPayload>,
    /// One target for each copy, in the order of the offer.
    candidates: Vec<TargetRef>,
    /// The question of the order, when there is more than one copy.
    groups: Vec<PendingTargetGroup>,
    base_choices: StackChoices,
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    request: Request<'_>,
    resolving_is_ability: bool,
) -> MagicOutcome {
    let Some(context) = context(engine, request) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if context.groups.is_empty() {
        finish(engine, meta, stack_object, request, None)
    } else if resolving_is_ability {
        engine.suspend_resolution_ability_for_targets(
            meta,
            stack_object,
            context.copier,
            context.groups,
            context.base_choices,
        )
    } else {
        engine.suspend_spell_resolution_for_targets(
            meta,
            stack_object,
            context.copier,
            context.groups,
            context.base_choices,
        )
    }
}

pub(super) fn target_context(
    engine: &MagicEngine,
    request: Request<'_>,
) -> Option<(Vec<PendingTargetGroup>, StackChoices)> {
    let context = context(engine, request)?;
    Some((context.groups, context.base_choices))
}

fn context(engine: &MagicEngine, request: Request<'_>) -> Option<EachContext> {
    let (payload, offered, base_choices) = offered_targets(engine, request.copier, request.source)?;
    // No copy is made of a spell that can't be copied (rule 101.2).
    let candidates = if super::copy_spell::can_be_copied(engine, request.source)? {
        candidates(engine, request, &payload, &offered)?
    } else {
        Vec::new()
    };
    let count = u32::try_from(candidates.len()).ok()?;
    let groups = if count > 1 {
        vec![PendingTargetGroup {
            id: 0,
            minimum: count,
            maximum: count,
            ordered: true,
            allow_repeated: false,
            legal_targets: candidates
                .iter()
                .filter_map(|candidate| match candidate {
                    TargetRef::Player(player) => Some(Target::Player(*player)),
                    TargetRef::Object(object) => Some(Target::Object(*object)),
                    TargetRef::Team(_) => None,
                })
                .collect(),
            candidate_partitions: Vec::new(),
            relations: Vec::new(),
        }]
    } else {
        Vec::new()
    };
    Some(EachContext {
        copier: request.copier,
        payload: Some(payload),
        candidates,
        groups,
        base_choices,
    })
}

/// The players and objects that each target of a copy can be.
fn candidates(
    engine: &MagicEngine,
    request: Request<'_>,
    payload: &CopyPayload,
    offered: &[PendingTargetGroup],
) -> Option<Vec<TargetRef>> {
    // An original with no target has nothing for a copy to target.
    let Some(first) = offered.first() else {
        return Some(Vec::new());
    };
    // One player or object cannot fill two places of one instance of
    // "target", nor two places that must differ.
    if offered
        .iter()
        .any(|group| group.maximum != 1 && !group.allow_repeated)
        || offered.len() > 1 && requires_different_targets(engine, request.source)?
    {
        return Some(Vec::new());
    }
    let legal: Vec<BTreeSet<TargetRef>> = offered
        .iter()
        .map(|group| {
            group
                .legal_targets
                .iter()
                .map(|target| target_reference(*target))
                .collect()
        })
        .collect();
    let named: Vec<TargetRef> = if let Some(named) = request.named {
        named
            .iter()
            .filter_map(|object| match object {
                ObjectReference::Live(object) => Some(TargetRef::Object(*object)),
                // An object that left its zone cannot be targeted.
                ObjectReference::LastKnown(_) => None,
            })
            .collect()
    } else {
        let current: BTreeSet<&TargetRef> = payload.choices().targets().collect();
        first
            .legal_targets
            .iter()
            .map(|target| target_reference(*target))
            .filter(|candidate| !current.contains(candidate))
            .filter(|candidate| match candidate {
                TargetRef::Player(_) => true,
                TargetRef::Object(object) => engine
                    .state
                    .objects()
                    .get(*object)
                    .is_some_and(|state| matches!(state.role, ObjectRole::Permanent(_))),
                TargetRef::Team(_) => false,
            })
            .collect()
    };
    let mut seen = BTreeSet::new();
    Some(
        named
            .into_iter()
            .filter(|candidate| legal.iter().all(|group| group.contains(candidate)))
            .filter(|candidate| seen.insert(candidate.clone()))
            .collect(),
    )
}

fn requires_different_targets(engine: &MagicEngine, source: &ObjectReference) -> Option<bool> {
    let object = engine.rules_query().reference_object(source)?;
    let definition = match &object.role {
        ObjectRole::StackAbility(ability) => engine.pack.catalog().ability(ability.definition)?,
        ObjectRole::Spell(_) => engine.spell_ability(object.id)?,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return None,
    };
    Some(definition.targets.iter().any(|group| group.distinct))
}

/// The choices of one copy: every target is the one new target.
fn choices_for(original: &StackChoices, candidate: &TargetRef) -> StackChoices {
    let mut choices = original.clone();
    for group in &mut choices.target_groups {
        for target in &mut group.targets {
            target.clone_from(candidate);
        }
    }
    choices
}

/// The copies in the chosen order, or `None` for a bad answer.
fn order(context: &EachContext, selected: Option<&StackChoices>) -> Option<Vec<TargetRef>> {
    let Some(selected) = selected else {
        return context
            .groups
            .is_empty()
            .then(|| context.candidates.clone());
    };
    let [group] = selected.target_groups.as_slice() else {
        return None;
    };
    let chosen: BTreeSet<&TargetRef> = group.targets.iter().collect();
    let candidates: BTreeSet<&TargetRef> = context.candidates.iter().collect();
    (group.targets.len() == context.candidates.len() && chosen == candidates)
        .then(|| group.targets.clone())
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    request: Request<'_>,
    selected: Option<&StackChoices>,
) -> MagicOutcome {
    let Some(context) = context(engine, request) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let (Some(order), Some(payload)) = (order(&context, selected), context.payload.as_ref()) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Ok(ids) = engine
        .state
        .objects()
        .next_ids_with_limit(order.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
    else {
        return faulted(EngineFault::Arena);
    };
    let mut created = Vec::with_capacity(order.len());
    for (index, (copy, candidate)) in ids.into_iter().zip(&order).enumerate() {
        let Some(mut object) = super::copy_spell_object::create(
            engine,
            request.source,
            context.copier,
            copy,
            choices_for(payload.choices(), candidate),
            None,
        ) else {
            return faulted(EngineFault::SpellDefinition);
        };
        if super::copy_spell_object::number_occurrence(&mut object, index).is_none() {
            return faulted(EngineFault::Arena);
        }
        if let Some(definition) = request.exceptions
            && super::copy_spell_object::apply_exceptions(engine, &mut object, definition).is_none()
        {
            return faulted(EngineFault::SpellDefinition);
        }
        created.push(MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: RegionPlacement::Top,
        });
    }
    let resolving_is_ability = matches!(
        engine
            .state
            .objects()
            .get(stack_object)
            .map(|object| &object.role),
        Some(ObjectRole::StackAbility(_))
    );
    commit(engine, meta, stack_object, resolving_is_ability, created)
}
