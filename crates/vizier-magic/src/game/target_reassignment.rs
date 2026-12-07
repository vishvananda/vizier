//! Resolution of an effect that replaces one target of a spell.

use vizier_content_magic::{AbilityDefinition, ColorSet, TargetPredicate};
use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted};
use super::evaluator::ProgramEffect;
use super::query::AbilityTargetQueries;
use super::resolve::{start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTargetGroup, Target};
use crate::state::{
    GameInt, MagicEventKind, ObjectReference, ObjectRole, RulesSource, SpellState,
    StackAbilityState, StackChoices, TargetRef, ZoneChangeRequest, derive_copiable_values,
};

pub(super) fn spell_target_defines_x(definition: &AbilityDefinition) -> bool {
    matches!(
        definition.targets.as_slice(),
        [group] if group.predicate == TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue
            && group.minimum == 1 && group.maximum == 1
    )
}

pub(super) fn spell_target_cost(
    query: super::query::RulesQuery<'_>,
    target: &TargetRef,
) -> Option<GameInt> {
    let TargetRef::Object(object) = target else {
        return None;
    };
    query
        .object_reference_mana_value(&ObjectReference::Live(*object))?
        .get()
        .checked_mul(2)
        .map(GameInt::new)
}

struct ReassignmentContext {
    controller: PlayerId,
    target: ObjectId,
    target_spell: SpellState,
    groups: Vec<PendingTargetGroup>,
    base_choices: StackChoices,
    is_ability: bool,
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &SpellState,
    target: &TargetRef,
) -> MagicOutcome {
    let Some(context) = context(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if context.controller != spell.controller || target != &TargetRef::Object(context.target) {
        return faulted(EngineFault::ProgramEvaluation);
    }
    if context.groups.is_empty() {
        finish(engine, meta, stack_object, &context, None)
    } else {
        engine.suspend_spell_resolution_for_targets(
            meta,
            stack_object,
            context.controller,
            context.groups,
            context.base_choices,
        )
    }
}

pub(super) fn resolve_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    let [ProgramEffect::ReassignSpellTarget { target }] = effects else {
        return None;
    };
    let Some(context) = context_for_target(
        engine,
        ability.controller,
        target,
        target_is_player_only(definition),
        true,
    ) else {
        return Some(faulted(EngineFault::ProgramEvaluation));
    };
    Some(if context.groups.is_empty() {
        finish(engine, meta, stack_object, &context, None)
    } else {
        engine.suspend_resolution_ability_for_targets(
            meta,
            stack_object,
            context.controller,
            context.groups,
            context.base_choices,
        )
    })
}

pub(super) fn current_target_context(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(Vec<PendingTargetGroup>, StackChoices)> {
    let context = context(engine, stack_object)?;
    Some((context.groups, context.base_choices))
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<&StackChoices>,
) -> MagicOutcome {
    let Some(context) = context(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    finish(engine, meta, stack_object, &context, selected)
}

fn context(engine: &MagicEngine, stack_object: ObjectId) -> Option<ReassignmentContext> {
    let role = engine.state.objects().get(stack_object)?.role.clone();
    match role {
        ObjectRole::Spell(effect_spell) => {
            let ProgramEffect::ReassignSpellTarget { target } =
                reassignment_effect(engine, stack_object, &effect_spell)?
            else {
                return None;
            };
            context_for_target(engine, effect_spell.controller, &target, false, false)
        }
        ObjectRole::StackAbility(ability) => {
            let definition = engine.pack.catalog().ability(ability.definition)?;
            let ProgramEffect::ReassignSpellTarget { target } =
                reassignment_effect_for_ability(engine, &ability, definition)?
            else {
                return None;
            };
            context_for_target(
                engine,
                ability.controller,
                &target,
                target_is_player_only(definition),
                true,
            )
        }
        _ => None,
    }
}

fn context_for_target(
    engine: &MagicEngine,
    controller: PlayerId,
    target: &TargetRef,
    player_only: bool,
    is_ability: bool,
) -> Option<ReassignmentContext> {
    let TargetRef::Object(target) = target else {
        return None;
    };
    let ObjectRole::Spell(target_spell) = &engine.state.objects().get(*target)?.role else {
        return None;
    };
    if target_spell.choices.targets().count() != 1 {
        return None;
    }
    let (groups, base_choices) = if player_only
        && !target_spell
            .choices
            .targets()
            .any(|target| *target == TargetRef::Player(controller))
    {
        (Vec::new(), StackChoices::default())
    } else {
        let target_colors = derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            *target,
        )
        .ok()?
        .colors;
        replacement_target_context(engine, *target, target_spell, target_colors, player_only)?
    };
    Some(ReassignmentContext {
        controller,
        target: *target,
        target_spell: target_spell.as_ref().clone(),
        groups,
        base_choices,
        is_ability,
    })
}

fn reassignment_effect(
    engine: &MagicEngine,
    stack_object: ObjectId,
    spell: &SpellState,
) -> Option<ProgramEffect> {
    let ability = engine.spell_ability(stack_object)?;
    let (program, verification) = engine.pack.verified_program(spell.program)?;
    let parameters =
        super::resolve::spell_program_inputs(program, ability, &spell.choices, spell.controller)?;
    let queries = AbilityTargetQueries {
        observation: crate::game::query::TargetObservation::default(),
        query: engine.rules_query(),
        ability: ability.id,
        groups: &ability.targets,
        choices: &spell.choices,
        source_controller: spell.controller,
        source: ObjectReference::Live(stack_object),
        variables: Some(&spell.choices.variables),
    };
    let mut effects = super::evaluator::evaluate_verified(
        &queries,
        engine.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .ok()?;
    (effects.len() == 1).then(|| effects.pop()).flatten()
}

fn reassignment_effect_for_ability(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
) -> Option<ProgramEffect> {
    let mut effects = super::triggers::conditional_stack_effects(
        engine.rules_query(),
        ability,
        definition,
        true,
        None,
        &ability.choices,
    )
    .ok()?;
    (effects.len() == 1).then(|| effects.pop()).flatten()
}

fn target_is_player_only(definition: &AbilityDefinition) -> bool {
    definition.targets.as_slice().first().is_some_and(|target| {
        target.predicate == TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue
    })
}

fn replacement_target_context(
    engine: &MagicEngine,
    target: ObjectId,
    target_spell: &SpellState,
    source_colors: ColorSet,
    player_only: bool,
) -> Option<(Vec<PendingTargetGroup>, StackChoices)> {
    let ability = engine.spell_ability(target)?;
    let mut groups = engine.legal_target_groups_for_ability(
        ability,
        target_spell.controller,
        &ObjectReference::Live(target),
        super::actions::TargetOfferBindings {
            observation: crate::game::query::TargetObservation::default(),
            variables: Some(&target_spell.choices.variables),
            modes: Some(&target_spell.choices.modes),
            choices: Some(&target_spell.choices),
            source_colors: Some(source_colors),
        },
    );
    if groups.len() != target_spell.choices.target_groups.len() {
        return None;
    }
    for (group, original) in groups.iter_mut().zip(&target_spell.choices.target_groups) {
        if original.restriction.0 != group.id {
            return None;
        }
        let count = u32::try_from(original.targets.len()).ok()?;
        group.minimum = count;
        group.maximum = count;
        // CR 115.7b: each target may be changed only to another legal target,
        // so the target the spell already has is not a candidate. A group with
        // no other legal target keeps its original target and is not offered.
        group.legal_targets.retain(|candidate| {
            !original
                .targets
                .contains(&super::actions::target_reference(*candidate))
        });
        if player_only {
            group
                .legal_targets
                .retain(|candidate| matches!(candidate, Target::Player(_)));
        }
    }
    groups.retain(|group| group.maximum != 0 && !group.legal_targets.is_empty());
    let mut base_choices = target_spell.choices.clone();
    base_choices.target_groups.clear();
    base_choices.divisions.clear();
    Some((groups, base_choices))
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    context: &ReassignmentContext,
    selected: Option<&StackChoices>,
) -> MagicOutcome {
    let mut choices = context.target_spell.choices.clone();
    if let Some(selected) = selected {
        if selected.target_groups.len() != context.groups.len() {
            return faulted(EngineFault::ProgramEvaluation);
        }
        for replacement in &selected.target_groups {
            let Some(original) = choices
                .target_groups
                .iter_mut()
                .find(|group| group.restriction == replacement.restriction)
            else {
                return faulted(EngineFault::ProgramEvaluation);
            };
            original.targets.clone_from(&replacement.targets);
        }
    }
    let changed = choices != context.target_spell.choices;
    let stack_exit = if context.is_ability {
        ZoneChangeRequest::retire(stack_object)
    } else {
        let Some(owner) = engine.owner(stack_object) else {
            return faulted(EngineFault::SpellOwner);
        };
        match super::zone_move::to_graveyard(engine.rules_query(), stack_object, owner) {
            Ok(request) => request,
            Err(error) => return faulted(error),
        }
    };
    let mut after = Vec::new();
    if changed {
        after.push(MagicEventKind::StackChoicesChanged {
            object: context.target,
            before: context.target_spell.choices.clone(),
            after: Box::new(choices),
        });
    }
    after.push(stop_resolving(engine, stack_object));
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            payment_prefix: Vec::new(),
            before: vec![start_resolving(engine, stack_object)],
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: vec![vec![stack_exit]],
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}
