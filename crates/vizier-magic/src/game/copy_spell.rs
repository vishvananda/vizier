use vizier_content_magic::ColorSet;
use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted};
use super::evaluator::ProgramEffect;
use super::query::AbilityTargetQueries;
use super::resolve::{start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTargetGroup};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, RulesSource, SpellState,
    StackAbilityState, StackChoices, TargetRef, ZoneChangeRequest, derive_copiable_values,
};

struct CopyContext {
    controller: PlayerId,
    target: ObjectReference,
    count: u16,
    is_ability: bool,
    payload: CopyPayload,
    groups: Vec<PendingTargetGroup>,
    base_choices: StackChoices,
    replacement_colors: Option<ColorSet>,
    loyalty_x: bool,
}

#[derive(Clone)]
enum CopyPayload {
    Spell(SpellState),
    Ability(StackAbilityState),
}
impl CopyPayload {
    fn choices(&self) -> &StackChoices {
        match self {
            Self::Spell(spell) => &spell.choices,
            Self::Ability(ability) => &ability.choices,
        }
    }
}

impl CopyContext {
    fn target_spell_object(&self) -> ObjectId {
        match self.target {
            ObjectReference::Live(id) => id,
            ObjectReference::LastKnown(_) => unreachable!("target spell is live"),
        }
    }
}

pub(super) fn resolve_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    let [effect @ (ProgramEffect::CopyStackObject { .. } | ProgramEffect::CopyTargetSpell { .. })] =
        effects
    else {
        return None;
    };
    let Some(context) = context_for_effect(engine, ability.controller, effect, true) else {
        return Some(faulted(EngineFault::ProgramEvaluation));
    };
    Some(if context.groups.is_empty() {
        finish(engine, meta, object, &context, None)
    } else {
        engine.suspend_resolution_ability_for_targets(
            meta,
            object,
            context.controller,
            context.groups,
            context.base_choices,
        )
    })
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
    if context.controller != spell.controller
        || target != &TargetRef::Object(context.target_spell_object())
    {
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

fn context(engine: &MagicEngine, stack_object: ObjectId) -> Option<CopyContext> {
    if let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack_object)?.role {
        let definition = engine.pack.catalog().ability(ability.definition)?;
        let effects = super::triggers::conditional_stack_effects(
            engine.rules_query(),
            ability,
            definition,
            true,
            None,
            &ability.choices,
        )
        .ok()?;
        let [effect] = effects.as_slice() else {
            return None;
        };
        return context_for_effect(engine, ability.controller, effect, true);
    }
    let ObjectRole::Spell(copy_effect) = &engine.state.objects().get(stack_object)?.role else {
        return None;
    };
    let effect = copy_action_effect(engine, stack_object, copy_effect)?;
    context_for_effect(engine, copy_effect.controller, &effect, false)
}

fn context_for_effect(
    engine: &MagicEngine,
    controller: PlayerId,
    effect: &ProgramEffect,
    is_ability: bool,
) -> Option<CopyContext> {
    if let ProgramEffect::CopyStackObject {
        source,
        count,
        loyalty_x,
    } = effect
    {
        return context_for_source(engine, controller, source, *count, *loyalty_x);
    }
    let ProgramEffect::CopyTargetSpell {
        target,
        replace_colors,
        colors,
        may_choose_new_targets,
    } = effect
    else {
        return None;
    };
    let TargetRef::Object(target) = target else {
        return None;
    };
    let ObjectRole::Spell(target_spell) = &engine.state.objects().get(*target)?.role else {
        return None;
    };
    let replacement_colors = replace_colors.then_some(*colors);
    let target_colors = replacement_colors.unwrap_or(
        derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            *target,
        )
        .ok()?
        .colors,
    );
    let (mut groups, base_choices) = replacement_target_context(
        engine,
        &ObjectReference::Live(*target),
        target_spell,
        controller,
        target_colors,
        *may_choose_new_targets,
    )?;
    if is_ability {
        for group in &mut groups {
            group.minimum = 0;
        }
    }
    Some(CopyContext {
        controller,
        target: ObjectReference::Live(*target),
        count: 1,
        is_ability,
        payload: CopyPayload::Spell(target_spell.as_ref().clone()),
        groups,
        base_choices,
        replacement_colors,
        loyalty_x: false,
    })
}

fn copy_action_effect(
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

fn replacement_target_context(
    engine: &MagicEngine,
    target: &ObjectReference,
    target_spell: &SpellState,
    controller: PlayerId,
    copy_colors: ColorSet,
    may_choose_new_targets: bool,
) -> Option<(Vec<PendingTargetGroup>, StackChoices)> {
    if !may_choose_new_targets {
        return Some((Vec::new(), target_spell.choices.clone()));
    }
    if target_spell.choices.target_groups.is_empty() {
        return Some((Vec::new(), target_spell.choices.clone()));
    }
    let object = engine.rules_query().reference_object(target)?;
    let card = object.representation.card_like()?;
    let ability = engine
        .pack
        .spell_ability_definition_for_face(card.face.face)?;
    let mut groups = engine.legal_target_groups_for_ability(
        ability,
        controller,
        target,
        super::actions::TargetOfferBindings {
            observation: crate::game::query::TargetObservation::default(),
            variables: Some(&target_spell.choices.variables),
            modes: Some(&target_spell.choices.modes),
            choices: Some(&target_spell.choices),
            source_colors: Some(copy_colors),
        },
    );
    groups = super::splice::append_target_groups(
        engine,
        controller,
        target,
        &target_spell.choices,
        Some(copy_colors),
        groups,
    );
    target_groups_for_copy(groups, &target_spell.choices)
}

fn target_groups_for_copy(
    mut groups: Vec<PendingTargetGroup>,
    choices: &StackChoices,
) -> Option<(Vec<PendingTargetGroup>, StackChoices)> {
    if groups.len() != choices.target_groups.len() {
        return None;
    }
    for (group, original) in groups.iter_mut().zip(&choices.target_groups) {
        if original.restriction.0 != group.id {
            return None;
        }
        let count = u32::try_from(original.targets.len()).ok()?;
        group.minimum = count;
        group.maximum = count;
    }
    groups.retain(|group| group.maximum != 0);
    let mut base_choices = choices.clone();
    base_choices.target_groups.clear();
    base_choices.divisions.clear();
    Some((groups, base_choices))
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    context: &CopyContext,
    selected: Option<&StackChoices>,
) -> MagicOutcome {
    let mut choices = context.payload.choices().clone();
    if let Some(selected) = selected.filter(|_| !context.is_ability) {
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
    let stack_exit = if context.is_ability {
        ZoneChangeRequest::retire(stack_object)
    } else {
        let Some(owner) = engine.owner(stack_object) else {
            return faulted(EngineFault::SpellOwner);
        };
        match super::adventure_layout::resolved_spell_move(
            engine.rules_query(),
            stack_object,
            owner,
        ) {
            Ok(request) => request,
            Err(error) => return faulted(error),
        }
    };
    let Ok(ids) = engine.state.objects().next_ids_with_limit(
        usize::from(context.count),
        super::MAXIMUM_LIVE_ARENA_ENTRIES,
    ) else {
        return faulted(EngineFault::Arena);
    };
    let mut before = vec![start_resolving(engine, stack_object)];
    for (index, copy) in ids.into_iter().enumerate() {
        let choices = if context.is_ability {
            copy_choices(context, selected, index)
        } else {
            Some(choices.clone())
        };
        let Some(choices) = choices else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        let Some(mut object) = super::copy_spell_object::create(
            engine,
            &context.target,
            context.controller,
            copy,
            choices,
            context.replacement_colors,
        ) else {
            return faulted(EngineFault::SpellDefinition);
        };
        if context.loyalty_x
            && super::casualty_variable::apply_copy_exception(engine, &mut object).is_none()
        {
            return faulted(EngineFault::ProgramEvaluation);
        }
        before.push(MagicEventKind::ObjectCreated {
            object,
            placement: RegionPlacement::Top,
        });
    }
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            payment_prefix: Vec::new(),
            before,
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
            after: vec![stop_resolving(engine, stack_object)],
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}

fn context_for_source(
    engine: &MagicEngine,
    controller: PlayerId,
    source: &ObjectReference,
    count: u16,
    loyalty_x: bool,
) -> Option<CopyContext> {
    let query = engine.rules_query();
    let object = query.reference_object(source)?;
    let (payload, original_groups, base_choices) = match &object.role {
        ObjectRole::Spell(spell) => {
            let colors = crate::state::copiable_values_for_object(
                object,
                engine.pack.catalog(),
                &engine.characteristic_rules,
            )
            .ok()?
            .colors;
            let (groups, choices) =
                replacement_target_context(engine, source, spell, controller, colors, true)?;
            (CopyPayload::Spell(spell.as_ref().clone()), groups, choices)
        }
        ObjectRole::StackAbility(ability) => {
            let definition = engine.pack.catalog().ability(ability.definition)?;
            let groups = engine.legal_target_groups_for_ability(
                definition,
                controller,
                &ability.source,
                super::actions::TargetOfferBindings {
                    observation: crate::game::query::TargetObservation::default(),
                    variables: Some(&ability.choices.variables),
                    modes: Some(&ability.choices.modes),
                    choices: Some(&ability.choices),
                    source_colors: None,
                },
            );
            let (groups, choices) = target_groups_for_copy(groups, &ability.choices)?;
            (
                CopyPayload::Ability(ability.as_ref().clone()),
                groups,
                choices,
            )
        }
        _ => return None,
    };
    let mut groups = Vec::new();
    for _ in 0..count {
        for original in &original_groups {
            let mut group = original.clone();
            group.id = u32::try_from(groups.len()).ok()?;
            group.minimum = 0; // Keeping the original targets is always permitted.
            groups.push(group);
        }
    }
    Some(CopyContext {
        controller,
        target: source.clone(),
        payload,
        groups,
        base_choices,
        replacement_colors: None,
        loyalty_x,
        count,
        is_ability: true,
    })
}

fn copy_choices(
    context: &CopyContext,
    selected: Option<&StackChoices>,
    index: usize,
) -> Option<StackChoices> {
    let mut choices = context.payload.choices().clone();
    let Some(selected) = selected else {
        return Some(choices);
    };
    if selected.target_groups.len() != context.groups.len() {
        return None;
    }
    let count = usize::from(context.count);
    let width = context.groups.len().checked_div(count)?;
    let mut offered = choices
        .target_groups
        .iter_mut()
        .filter(|g| !g.targets.is_empty());
    for selection in &selected.target_groups[index * width..(index + 1) * width] {
        let group = offered.next()?;
        if selection.targets.is_empty() {
            continue;
        }
        if selection.targets.len() != group.targets.len() {
            return None;
        }
        group.targets.clone_from(&selection.targets);
    }
    Some(choices)
}
