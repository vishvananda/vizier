use vizier_content_magic::{AbilityDefId, ColorSet};
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::target_relation::TargetGroupRule;

use super::command::{
    BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted, initial_mutations,
};
use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::in_flight::{InFlightStage, InFlightSubject};
use super::query::AbilityTargetQueries;
use super::resolve::{start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTargetGroup, Target};
use crate::state::{
    MagicEventKind, MagicState, ObjectReference, ObjectRole, RegionPlacement, RulesSource,
    SpellState, StackAbilityState, StackChoices, TargetRef, ZoneChangeRequest,
    derive_copiable_values,
};

pub(super) struct CopyContext {
    controller: PlayerId,
    pub(super) target: ObjectReference,
    count: u16,
    is_ability: bool,
    payload: CopyPayload,
    pub(super) groups: Vec<PendingTargetGroup>,
    pub(super) base_choices: StackChoices,
    replacement_colors: Option<ColorSet>,
    loyalty_x: bool,
    /// The copies are those of an epic trigger (rule 702.50a).
    epic: bool,
    /// The definition that lists the exceptions of each copy (rule 707.9).
    exceptions: Option<vizier_content_magic::TokenDefId>,
    /// The uses of a limit that the resolution records with its copies.
    marks: Vec<MagicEventKind>,
}

#[derive(Clone)]
pub(super) enum CopyPayload {
    Spell(SpellState),
    Ability(StackAbilityState),
}
impl CopyPayload {
    pub(super) fn choices(&self) -> &StackChoices {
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
    if let [effect] = effects
        && let Some(request) = each_request(ability.controller, effect)
    {
        return Some(super::copy_spell_each::resolve(
            engine, meta, object, request, true,
        ));
    }
    if let [ProgramEffect::DemonstrateCopy { source }] = effects {
        return Some(super::demonstrate_copy::resolve(
            engine,
            meta,
            object,
            ability.controller,
            source,
        ));
    }
    let (copy, taken) = split_ability_effects(effects)?;
    if !matches!(
        copy,
        ProgramEffect::CopyStackObject { .. } | ProgramEffect::CopyTargetSpell { .. }
    ) {
        return None;
    }
    let Some(mut context) = context_for_effect(engine, ability.controller, copy, true) else {
        return Some(faulted(EngineFault::ProgramEvaluation));
    };
    context.marks = match marks(engine, &ability.source, ability.controller, &taken) {
        Ok(marks) => marks,
        Err(error) => return Some(faulted(error)),
    };
    context.epic = is_epic(engine, ability.definition);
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

/// "You may pay. If you do, copy that spell" (rules 707.10 and 608.2c): the
/// payment of `prefix` commits with the choice of the new targets, or with the
/// copies if there is none. `paid` is the state after the payment. The choice
/// does not evaluate the payment again: the copy effect and the state give it.
///
/// Work: linear in the program and in the targets that the copy offers.
pub(super) fn resolve_paid_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    paid: MagicState,
    prefix: BoundaryPlan,
) -> Option<MagicOutcome> {
    let copy = engine.query_staged_state(paid, |view| {
        let (controller, effect, is_ability) = resolving_effect(view, object)?;
        matches!(
            effect,
            ProgramEffect::CopyStackObject { .. } | ProgramEffect::CopyTargetSpell { .. }
        )
        .then(|| {
            let context = resolving_context(view, object, controller, &effect, is_ability)?;
            let created = context
                .groups
                .is_empty()
                .then(|| created_copies(view, &context, None))
                .transpose()?;
            Ok((context, created))
        })
    })?;
    let (context, created) = match copy {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    engine.in_flight = None;
    if let Some(created) = created {
        return Some(commit_after(engine, meta, object, true, prefix, created));
    }
    let Some(reference) = engine.rules_query().resolution_reference(object) else {
        return Some(faulted(EngineFault::StackObject));
    };
    Some(engine.commit_resolution_pause_initial(
        meta,
        RulesSource::Object(reference),
        initial_mutations(prefix),
        ResolutionDecision {
            subject: InFlightSubject::ResolutionAbility(object),
            player: context.controller,
            stage: InFlightStage::Targets {
                groups: context.groups,
                choices: context.base_choices,
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    ))
}

/// A resolving spell that copies another, once or for each recipient.
pub(super) fn resolve_spell_copies(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &SpellState,
    effect: &ProgramEffect,
) -> MagicOutcome {
    if let Some(request) = each_request(spell.controller, effect) {
        return super::copy_spell_each::resolve(engine, meta, stack_object, request, false);
    }
    let Some(context) = context_for_effect(engine, spell.controller, effect, false) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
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
    // A resolving spell that copies itself asks after its program ended.
    if let Some(cursor) = engine.in_flight.as_ref().filter(|cursor| {
        matches!(
            cursor.stage,
            super::in_flight::InFlightStage::Targets { .. }
        )
    }) && super::copy_spell_resolving::holds(engine, stack_object)
    {
        let context =
            super::copy_spell_resolving::context(engine, stack_object, cursor.decision_player)?;
        return Some((context.groups, context.base_choices));
    }
    let (controller, effect, is_ability) = resolving_effect(engine, stack_object)?;
    if let ProgramEffect::DemonstrateCopy { source } = &effect {
        let player = engine
            .in_flight
            .as_ref()
            .map_or(controller, |cursor| cursor.decision_player);
        return super::demonstrate_copy::target_context(
            engine,
            stack_object,
            controller,
            source,
            player,
        );
    }
    if let Some(request) = each_request(controller, &effect) {
        return super::copy_spell_each::target_context(engine, request);
    }
    let context = context_for_effect(engine, controller, &effect, is_ability)?;
    Some((context.groups, context.base_choices))
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    decision_player: PlayerId,
    selected: Option<&StackChoices>,
) -> MagicOutcome {
    if super::copy_spell_resolving::holds(engine, stack_object) {
        let Some(context) =
            super::copy_spell_resolving::context(engine, stack_object, decision_player)
        else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        return finish(engine, meta, stack_object, &context, selected);
    }
    let Some((controller, effect, is_ability)) = resolving_effect(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if let ProgramEffect::DemonstrateCopy { source } = &effect {
        return super::demonstrate_copy::finish(
            engine,
            meta,
            stack_object,
            controller,
            source,
            decision_player,
            selected,
        );
    }
    if let Some(request) = each_request(controller, &effect) {
        return super::copy_spell_each::finish(engine, meta, stack_object, request, selected);
    }
    let context = match resolving_context(engine, stack_object, controller, &effect, is_ability) {
        Ok(context) => context,
        Err(error) => return faulted(error),
    };
    finish(engine, meta, stack_object, &context, selected)
}

fn context(engine: &MagicEngine, stack_object: ObjectId) -> Option<CopyContext> {
    let (controller, effect, is_ability) = resolving_effect(engine, stack_object)?;
    resolving_context(engine, stack_object, controller, &effect, is_ability).ok()
}

/// The controller of the resolving object, its one effect, and whether the
/// object is an ability.
fn resolving_effect(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, ProgramEffect, bool)> {
    if let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack_object)?.role {
        let definition = engine.pack.catalog().ability(ability.definition)?;
        let mut effects = super::triggers::conditional_stack_effects(
            engine.rules_query(),
            ability,
            definition,
            true,
            None,
            &ability.choices,
        )
        .ok()?;
        let effect = split_ability_effects(&effects)?.0.clone();
        effects.clear();
        return Some((ability.controller, effect, true));
    }
    let ObjectRole::Spell(copy_effect) = &engine.state.objects().get(stack_object)?.role else {
        return None;
    };
    let effect = copy_action_effect(engine, stack_object, copy_effect)?;
    Some((copy_effect.controller, effect, false))
}

/// Separate the single copy effect from the use marks that commit with it
/// (rule 603.2h). A program with another effect resolves instruction by
/// instruction (`resolution_evaluation::stack_copy`).
fn split_ability_effects(effects: &[ProgramEffect]) -> Option<(&ProgramEffect, Vec<AbilityDefId>)> {
    let mut taken = Vec::new();
    let mut copy = None;
    for effect in effects {
        if let ProgramEffect::CoreAction(CoreActionEffect::TakeAbilityAction { ability }) = effect {
            taken.push(*ability);
        } else if matches!(
            effect,
            ProgramEffect::CopyStackObject { .. }
                | ProgramEffect::CopyTargetSpell { .. }
                | ProgramEffect::CopyStackObjectForEach { .. }
                | ProgramEffect::DemonstrateCopy { .. }
        ) {
            if copy.replace(effect).is_some() {
                return None;
            }
        } else {
            return None;
        }
    }
    copy.map(|copy| (copy, taken))
}

/// The events that record the uses. They commit with the copies, so the
/// program still offers the action while the new targets are chosen.
fn marks(
    engine: &MagicEngine,
    source: &ObjectReference,
    player: PlayerId,
    taken: &[AbilityDefId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events = Vec::new();
    for ability in taken {
        super::trigger_once_each_turn::take_action(
            engine.rules_query(),
            source,
            player,
            *ability,
            &mut events,
        )?;
    }
    Ok(events)
}

/// The context of the copy that the resolving object makes, with the uses
/// that its resolution records.
fn resolving_context(
    engine: &MagicEngine,
    stack_object: ObjectId,
    controller: PlayerId,
    effect: &ProgramEffect,
    is_ability: bool,
) -> Result<CopyContext, EngineFault> {
    let mut context = context_for_effect(engine, controller, effect, is_ability)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let Some(ObjectRole::StackAbility(ability)) = engine
        .state
        .objects()
        .get(stack_object)
        .map(|object| &object.role)
    else {
        return Ok(context);
    };
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let effects = super::triggers::conditional_stack_effects(
        engine.rules_query(),
        ability,
        definition,
        true,
        None,
        &ability.choices,
    )?;
    let (_, taken) = split_ability_effects(&effects).ok_or(EngineFault::ProgramEvaluation)?;
    context.epic = is_epic(engine, ability.definition);
    context.marks = marks(engine, &ability.source, ability.controller, &taken)?;
    Ok(context)
}

/// The context of the copies of one instruction of a sequence.
pub(super) fn instruction_context(
    engine: &MagicEngine,
    stack_object: ObjectId,
    request: &crate::state::StackCopyInstruction,
) -> Result<CopyContext, EngineFault> {
    let effect = ProgramEffect::CopyStackObject {
        loyalty_x: request.loyalty_x,
        source: request.source.clone(),
        count: request.count,
        may_choose_new_targets: request.may_choose_new_targets,
        controller: Some(request.controller),
        exceptions: request.exceptions,
        permanent_exceptions: request.permanent_exceptions,
    };
    let mut context = context_for_effect(engine, request.controller, &effect, true)
        .ok_or(EngineFault::ProgramEvaluation)?;
    if let Some(ObjectRole::StackAbility(ability)) = engine
        .state
        .objects()
        .get(stack_object)
        .map(|object| &object.role)
    {
        context.epic = is_epic(engine, ability.definition);
    }
    Ok(context)
}

fn is_epic(engine: &MagicEngine, ability: AbilityDefId) -> bool {
    let catalog = engine.pack.catalog();
    catalog.ability(ability).is_some_and(|ability| {
        vizier_content_magic::cipher_program::is_epic_trigger(catalog, ability)
    })
}

fn each_request(
    controller: PlayerId,
    effect: &ProgramEffect,
) -> Option<super::copy_spell_each::Request<'_>> {
    let ProgramEffect::CopyStackObjectForEach {
        source,
        copier,
        named,
        exceptions,
    } = effect
    else {
        return None;
    };
    Some(super::copy_spell_each::Request {
        source,
        copier: copier.unwrap_or(controller),
        named: named.as_deref(),
        exceptions: *exceptions,
    })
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
        may_choose_new_targets,
        controller: copies_of,
        exceptions,
        permanent_exceptions,
    } = effect
    {
        // The player who controls the copies also chooses their new targets
        // (rule 707.10c).
        let controller = copies_of.unwrap_or(controller);
        let mut context = context_for_source(engine, controller, source, *count, *loyalty_x)?;
        // Rule 707.10: a copy keeps the targets unless the effect lets its
        // controller change them.
        if !may_choose_new_targets {
            context.groups.clear();
        }
        context.exceptions = *exceptions;
        if *permanent_exceptions && !copies_permanent_spell(engine, source)? {
            context.exceptions = None;
        }
        return Some(context);
    }
    let ProgramEffect::CopyTargetSpell {
        target,
        replace_colors,
        colors,
        may_choose_new_targets,
        controller: copy_of,
        exceptions,
    } = effect
    else {
        return None;
    };
    let controller = copy_of.unwrap_or(controller);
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
    let count = u16::from(can_be_copied(engine, &ObjectReference::Live(*target))?);
    if count == 0 {
        groups.clear();
    }
    Some(CopyContext {
        controller,
        target: ObjectReference::Live(*target),
        count,
        is_ability,
        payload: CopyPayload::Spell(target_spell.as_ref().clone()),
        groups,
        base_choices,
        replacement_colors,
        marks: Vec::new(),
        loyalty_x: false,
        epic: false,
        exceptions: *exceptions,
    })
}

/// Whether an effect can copy `source`: an ability always, and a spell that
/// does not state otherwise (rule 101.2).
pub(super) fn can_be_copied(engine: &MagicEngine, source: &ObjectReference) -> Option<bool> {
    let query = engine.rules_query();
    let object = query.reference_object(source)?;
    if !matches!(object.role, ObjectRole::Spell(_)) {
        return Some(true);
    }
    // The spell of an epic copy can have left the stack (rule 702.50a).
    let characteristics = super::query::reference_characteristics(query, source)?;
    Some(!super::spell_prohibition::spell_cant_be_copied(
        query,
        &characteristics,
    ))
}

/// Whether a copy of `source` is a copy of a permanent spell, which becomes a
/// token (rule 707.10f): a spell that is neither an instant nor a sorcery.
fn copies_permanent_spell(engine: &MagicEngine, source: &ObjectReference) -> Option<bool> {
    let object = engine.rules_query().reference_object(source)?;
    if !matches!(object.role, ObjectRole::Spell(_)) {
        return Some(false);
    }
    let values = crate::state::copiable_values_for_object(
        object,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
    .ok()?;
    let types = &engine.pack.catalog().registries.card_types;
    Some(!["Instant", "Sorcery"].iter().any(|name| {
        types
            .id_for(name)
            .is_some_and(|id| values.type_line.card_types.contains(&id))
    }))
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
        settled: None,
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
    // A spell on the stack says which of its abilities announced the targets,
    // an Aura spell among them. A departed spell has its face.
    let ability = match target {
        ObjectReference::Live(id) => engine.spell_ability(*id)?,
        ObjectReference::LastKnown(_) => {
            let object = engine.rules_query().reference_object(target)?;
            let face = object.representation.card_like()?.face.face;
            engine.pack.spell_ability_definition_for_face(face)?
        }
    };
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
    keep_to_target_chooser(engine, ability, &target_spell.choices, &mut groups);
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

/// A new target of "target creature they control" is one of the player who
/// chose the original (rules 115.7 and 707.10c).
fn keep_to_target_chooser(
    engine: &MagicEngine,
    ability: &vizier_content_magic::AbilityDefinition,
    choices: &StackChoices,
    groups: &mut [PendingTargetGroup],
) {
    let Some(chooser) = choices.target_chooser() else {
        return;
    };
    for group in groups {
        let definition = usize::try_from(group.id)
            .ok()
            .and_then(|id| id.checked_sub(1))
            .and_then(|position| ability.targets.get(position));
        if definition.is_some_and(super::query::stays_with_its_chooser) {
            group.legal_targets.retain(|target| {
                matches!(target, Target::Object(object) if engine.controller(*object) == Some(chooser))
            });
        }
    }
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
    if selected.is_some_and(|selected| !new_targets_agree(context, selected)) {
        return super::command::rejected(super::CommandRejection::IllegalTargetDecision);
    }
    let created = match created_copies(engine, context, selected) {
        Ok(created) => created,
        Err(error) => return faulted(error),
    };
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

/// Whether a new target differs from what the other groups of its copy end
/// with, the targets that stay among them (rule 115.7d): "each mode must
/// target a different player" holds for the copy as a whole. A group with no
/// new target keeps its own.
pub(super) fn new_targets_agree(context: &CopyContext, selected: &StackChoices) -> bool {
    let kept = context
        .payload
        .choices()
        .target_groups
        .iter()
        .filter(|group| !group.targets.is_empty())
        .collect::<Vec<_>>();
    let ends_with = context
        .groups
        .iter()
        .zip(&selected.target_groups)
        .zip(kept.iter().cycle())
        .map(|((group, selection), original)| {
            let targets = if selection.targets.is_empty() {
                &original.targets
            } else {
                &selection.targets
            };
            (group, targets)
        })
        .collect::<Vec<_>>();
    ends_with.iter().all(|(group, targets)| {
        group.relations.iter().all(|relation| {
            let TargetGroupRule::OtherThanGroup(other) = relation.rule else {
                return true;
            };
            !ends_with.iter().any(|(named, earlier)| {
                named.id == other && earlier.iter().any(|target| targets.contains(target))
            })
        })
    })
}

/// The copies of one copy instruction, with their targets.
pub(super) fn created_copies(
    engine: &MagicEngine,
    context: &CopyContext,
    selected: Option<&StackChoices>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut choices = context.payload.choices().clone();
    if let Some(selected) = selected.filter(|_| !context.is_ability) {
        if selected.target_groups.len() != context.groups.len() {
            return Err(EngineFault::ProgramEvaluation);
        }
        for replacement in &selected.target_groups {
            let Some(original) = choices
                .target_groups
                .iter_mut()
                .find(|group| group.restriction == replacement.restriction)
            else {
                return Err(EngineFault::ProgramEvaluation);
            };
            original.targets.clone_from(&replacement.targets);
        }
    }
    let Ok(ids) = engine.state.objects().next_ids_with_limit(
        usize::from(context.count),
        super::MAXIMUM_LIVE_ARENA_ENTRIES,
    ) else {
        return Err(EngineFault::Arena);
    };
    let mut created = context.marks.clone();
    created.reserve(ids.len());
    for (index, copy) in ids.into_iter().enumerate() {
        let choices = if context.is_ability {
            copy_choices(context, selected, index)
        } else {
            Some(choices.clone())
        };
        let Some(choices) = choices else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let Some(mut object) = super::copy_spell_object::create(
            engine,
            &context.target,
            context.controller,
            copy,
            choices,
            context.replacement_colors,
        ) else {
            return Err(EngineFault::SpellDefinition);
        };
        if super::copy_spell_object::number_occurrence(&mut object, index).is_none() {
            return Err(EngineFault::Arena);
        }
        if context.epic {
            super::epic::mark_copy(&mut object);
        }
        if context.loyalty_x
            && super::casualty_variable::apply_copy_exception(engine, &mut object).is_none()
        {
            return Err(EngineFault::ProgramEvaluation);
        }
        if let Some(definition) = context.exceptions
            && super::copy_spell_object::apply_exceptions(engine, &mut object, definition).is_none()
        {
            return Err(EngineFault::SpellDefinition);
        }
        created.push(MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: RegionPlacement::Top,
        });
    }
    Ok(created)
}

/// Put the copies on the stack and finish the object that made them.
pub(super) fn commit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    resolving_is_ability: bool,
    created: Vec<MagicEventKind>,
) -> MagicOutcome {
    // A spell that copies itself has resolved earlier instructions.
    let mut prefix = BoundaryPlan::default();
    if !engine.rules_query().is_resolving_object(stack_object) {
        prefix.before.push(start_resolving(engine, stack_object));
    }
    commit_after(
        engine,
        meta,
        stack_object,
        resolving_is_ability,
        prefix,
        created,
    )
}

/// `prefix` starts the resolution and holds what the resolution does before
/// the copies.
fn commit_after(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    resolving_is_ability: bool,
    mut prefix: BoundaryPlan,
    created: Vec<MagicEventKind>,
) -> MagicOutcome {
    prefix.post_middle.extend(created);
    let stack_exit = if resolving_is_ability {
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
    prefix.zone_change_batches.push(vec![stack_exit]);
    prefix.after.push(stop_resolving(engine, stack_object));
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        prefix,
        engine.priority_starter(),
    )
}

/// The object on the stack, the groups that its targets can change in, one
/// for each group that has targets, and its choices without them.
pub(super) fn offered_targets(
    engine: &MagicEngine,
    controller: PlayerId,
    source: &ObjectReference,
) -> Option<(CopyPayload, Vec<PendingTargetGroup>, StackChoices)> {
    let query = engine.rules_query();
    let object = query.reference_object(source)?;
    let offered = match &object.role {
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
                    // "That player" of a copied trigger is the one of its
                    // event (rule 707.10c).
                    observation: crate::game::query::TargetObservation::for_ability(
                        definition,
                        &ability.captured,
                        query,
                    ),
                    variables: Some(&ability.choices.variables),
                    modes: Some(&ability.choices.modes),
                    choices: Some(&ability.choices),
                    source_colors: None,
                },
            );
            let mut groups = groups;
            keep_to_target_chooser(engine, definition, &ability.choices, &mut groups);
            let (groups, choices) = target_groups_for_copy(groups, &ability.choices)?;
            (
                CopyPayload::Ability(ability.as_ref().clone()),
                groups,
                choices,
            )
        }
        _ => return None,
    };
    Some(offered)
}

pub(super) fn context_for_source(
    engine: &MagicEngine,
    controller: PlayerId,
    source: &ObjectReference,
    count: u16,
    loyalty_x: bool,
) -> Option<CopyContext> {
    let (payload, original_groups, base_choices) = offered_targets(engine, controller, source)?;
    // No copy is made of a spell that can't be copied, so no target is asked.
    let count = if can_be_copied(engine, source)? {
        count
    } else {
        0
    };
    let mut groups = Vec::new();
    for _ in 0..count {
        let first = u32::try_from(groups.len()).ok()?;
        for original in &original_groups {
            let mut group = original.clone();
            group.id = u32::try_from(groups.len()).ok()?;
            group.minimum = 0; // Keeping the original targets is always permitted.
            renumber_relations(&mut group, &original_groups, first)?;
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
        epic: false,
        marks: Vec::new(),
        count,
        is_ability: true,
        exceptions: None,
    })
}

/// A relation names another group by its id. The groups of a copy have new
/// ids, so each relation follows its group into the same copy.
fn renumber_relations(
    group: &mut PendingTargetGroup,
    originals: &[PendingTargetGroup],
    first: u32,
) -> Option<()> {
    let renumbered = |id: u32| {
        let position = originals.iter().position(|original| original.id == id)?;
        first.checked_add(u32::try_from(position).ok()?)
    };
    for relation in &mut group.relations {
        relation.rule = match relation.rule {
            TargetGroupRule::OtherThanGroup(other) => {
                TargetGroupRule::OtherThanGroup(renumbered(other)?)
            }
            TargetGroupRule::ControlledByChosenOf(other) => {
                TargetGroupRule::ControlledByChosenOf(renumbered(other)?)
            }
            TargetGroupRule::AtMostChosenOf(other) => {
                TargetGroupRule::AtMostChosenOf(renumbered(other)?)
            }
            rule @ (TargetGroupRule::Distinct
            | TargetGroupRule::Shared
            | TargetGroupRule::OnePerKey
            | TargetGroupRule::TotalAtMost(_)) => rule,
        };
    }
    Some(())
}

pub(super) fn copy_choices(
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
