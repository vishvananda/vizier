//! Resolution of a typed optional attachment after preceding ordered effects.

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::command::{BoundaryPlan, faulted};
use super::evaluator::ProgramEffect;
use super::resolve::{start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    Duration, MagicEventKind, ObjectReference, ObjectRole, RelationEndpoint, RelationKind,
    RelationState, RulesSource, StackAbilityState, StackChoices, TargetRef, ZoneChangeRequest,
    ZoneKind,
};

struct Instruction {
    player: PlayerId,
    source: ObjectReference,
    candidates: Vec<ObjectId>,
    destruction: super::resolve::DestructionPlan,
    return_source: bool,
    optional: bool,
}

fn instruction(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Result<Option<Instruction>, EngineFault> {
    let program = engine
        .pack
        .catalog()
        .program(ability.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let return_source = returns_source(program);
    if !return_source
        && !super::program_action::contains(&program.operations, ActionKind::MayAttachObject)
    {
        return Ok(None);
    }
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let effects = super::triggers::conditional_stack_effects(
        engine,
        ability,
        definition,
        true,
        None,
        &StackChoices::default(),
    )?;
    let mut attachment = None;
    let mut optional = true;
    let mut destruction = super::resolve::DestructionPlan {
        mutations: Vec::new(),
        requests: Vec::new(),
    };
    for effect in effects {
        match effect {
            ProgramEffect::Destroy {
                selection,
                regeneration_allowed,
            } if attachment.is_none() => {
                let next = engine.destruction_plan(selection, regeneration_allowed)?;
                destruction.mutations.extend(next.mutations);
                destruction.requests.extend(next.requests);
            }
            ProgramEffect::GraveyardAttachmentChoice {
                player,
                source,
                candidates,
                optional: value,
            } if attachment.is_none() => {
                optional = value;
                attachment = Some((player, source, candidates));
            }
            ProgramEffect::MayAttachObject {
                player,
                source,
                candidates,
            } if attachment.is_none() => attachment = Some((player, source, candidates)),
            _ => return Err(EngineFault::InvalidResolutionEffect),
        }
    }
    let Some((player, source, candidates)) = attachment else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let leaving = destruction
        .requests
        .iter()
        .map(|request| request.object)
        .collect::<BTreeSet<_>>();
    let source_is_present = match &source {
        ObjectReference::Live(source) if return_source => {
            let owner = engine.owner(*source);
            engine.state.objects().get(*source).is_some_and(|object| {
                matches!(&object.role, ObjectRole::ZoneCard)
                    && owner.is_some_and(|owner| {
                        object.location == engine.location(ZoneKind::Graveyard, Some(owner))
                    })
            })
        }
        ObjectReference::Live(source) => engine.state.objects().get(*source).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        }),
        ObjectReference::LastKnown(_) => false,
    };
    let mut candidates = candidates
        .into_iter()
        .filter_map(|candidate| match candidate {
            ObjectReference::Live(candidate)
                if source_is_present
                    && !leaving.contains(&candidate)
                    && engine.state.objects().get(candidate).is_some_and(|object| {
                        matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                    }) =>
            {
                if return_source {
                    match super::return_attachments::legal_return_attachment(engine, &source, player, candidate) {
                        Ok(true) => Some(Ok(candidate)),
                        Ok(false) => None,
                        Err(error) => Some(Err(error)),
                    }
                } else {
                    Some(Ok(candidate))
                }
            }
            ObjectReference::Live(_) => None,
            ObjectReference::LastKnown(_) => Some(Err(EngineFault::ProgramEvaluation)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    candidates.sort_unstable();
    candidates.dedup();
    Ok(Some(Instruction {
        player,
        source,
        candidates,
        destruction,
        return_source,
        optional,
    }))
}

pub(super) fn choice(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let instruction = instruction(engine, ability).ok()??;
    Some((instruction.player, instruction.candidates))
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    Some(choice(engine, engine.stack_ability(stack_object)?)?.1)
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    chosen: Option<ObjectId>,
) -> MagicOutcome {
    let Some(ability) =
        engine
            .state
            .objects()
            .get(stack_object)
            .and_then(|object| match &object.role {
                ObjectRole::StackAbility(ability) => Some(ability.as_ref().clone()),
                _ => None,
            })
    else {
        return faulted(EngineFault::StackObject);
    };
    let instruction = match instruction(engine, &ability) {
        Ok(Some(instruction)) => instruction,
        Ok(None) => return faulted(EngineFault::AbilityDefinition),
        Err(error) => return faulted(error),
    };
    if chosen.is_some_and(|chosen| !instruction.candidates.contains(&chosen)) {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let destruction = instruction.destruction;
    let old_relation = if instruction.return_source {
        None
    } else {
        attachment_from(engine, &instruction.source)
    };
    let old_leaves = old_relation
        .as_ref()
        .and_then(relation_target)
        .is_some_and(|old| {
            destruction
                .requests
                .iter()
                .any(|request| request.object == old)
        });
    let mut after = Vec::new();
    let mut zone_change_batches = Vec::new();
    if instruction.return_source {
        if let Some(chosen) = chosen {
            let ObjectReference::Live(source) = instruction.source else {
                return faulted(EngineFault::ProgramEvaluation);
            };
            let Some(request) = super::zone_move::plan(
                &*engine,
                &TargetRef::Object(source),
                engine.location(ZoneKind::Battlefield, None),
                instruction.player,
            )
            .ok()
            .flatten() else {
                return faulted(EngineFault::ZoneChange);
            };
            let Ok(batch) = engine.zone_batch(std::slice::from_ref(&request)) else {
                return faulted(EngineFault::ZoneChange);
            };
            let Some(returned_source) = batch
                .transitions
                .first()
                .and_then(|transition| transition.successors.first())
                .map(|successor| successor.object.id)
            else {
                return faulted(EngineFault::ZoneChange);
            };
            let Some(relation) = new_attachment(
                engine,
                &ObjectReference::Live(returned_source),
                chosen,
                None,
            ) else {
                return faulted(EngineFault::Arena);
            };
            after.push(MagicEventKind::RelationCreated(relation));
            zone_change_batches.push(vec![request]);
        }
    } else if let Some(chosen) = chosen
        && Some(chosen) != old_relation.as_ref().and_then(relation_target)
    {
        let Some(relation) =
            new_attachment(engine, &instruction.source, chosen, old_relation.as_ref())
        else {
            return faulted(EngineFault::Arena);
        };
        if !old_leaves && let Some(relation) = old_relation {
            after.push(MagicEventKind::RelationRemoved {
                relation: relation.id,
                before: relation,
            });
        }
        after.push(MagicEventKind::RelationCreated(relation));
    }
    after.push(stop_resolving(engine, stack_object));
    if !destruction.requests.is_empty() {
        zone_change_batches.push(destruction.requests);
    }
    zone_change_batches.push(vec![ZoneChangeRequest::retire(stack_object)]);
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ability.source),
        BoundaryPlan {
            payment_prefix: Vec::new(),
            before: std::iter::once(start_resolving(engine, stack_object))
                .chain(destruction.mutations)
                .collect(),
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches,
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}

fn attachment_from(engine: &MagicEngine, source: &ObjectReference) -> Option<RelationState> {
    let ObjectReference::Live(source) = source else {
        return None;
    };
    engine.state.relations().iter().find_map(|(_, relation)| {
        (relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(*source))
        .then(|| relation.clone())
    })
}

fn relation_target(relation: &RelationState) -> Option<ObjectId> {
    match relation.to {
        RelationEndpoint::Object(object) => Some(object),
        _ => None,
    }
}

fn new_attachment(
    engine: &MagicEngine,
    source: &ObjectReference,
    target: ObjectId,
    removed: Option<&RelationState>,
) -> Option<RelationState> {
    let ObjectReference::Live(source) = source else {
        return None;
    };
    let mut relations = engine.state.relations().allocation().clone();
    if let Some(removed) = removed {
        relations.remove(removed.id).ok()?;
    }
    let id = relations
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .ok()?
        .into_iter()
        .next()?;
    Some(RelationState {
        id,
        game: engine.state.active_game_id(),
        kind: RelationKind::Attachment,
        from: RelationEndpoint::Object(*source),
        to: RelationEndpoint::Object(target),
        source: RulesSource::Object(ObjectReference::Live(*source)),
        created_at: engine.state.next_timestamp,
        duration: Duration::WhileSource(ObjectReference::Live(*source)),
    })
}

pub(super) fn optional(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    engine
        .stack_ability(stack_object)
        .and_then(|ability| instruction(engine, ability).ok().flatten())
        .is_none_or(|instruction| instruction.optional)
}

fn returns_source(program: &vizier_rules::Program) -> bool {
    super::program_action::contains(&program.operations, ActionKind::GraveyardAttachmentChoice)
}

pub(super) fn prompt(engine: &MagicEngine, stack_object: Option<ObjectId>) -> &'static str {
    let Some(program) = stack_object
        .and_then(|object| engine.stack_ability(object))
        .and_then(|ability| engine.pack.catalog().program(ability.program))
    else {
        return "Choose a permanent to attach this Aura to";
    };
    if returns_source(program) {
        "Choose a creature to attach this Aura to"
    } else if super::program_action::contains(&program.operations, ActionKind::MayAttachObject) {
        "Choose a land to attach this Aura to"
    } else {
        "Choose a permanent to attach this Aura to"
    }
}
