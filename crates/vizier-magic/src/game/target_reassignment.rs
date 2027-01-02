//! New targets for a spell or ability on the stack (rule 115.7).
//!
//! One effect names the object, who chooses, and the rule. The legal targets
//! are those of the object itself, for its own controller. The object keeps
//! its number of targets and each division among them.
//!
//! A spell can draw cards, change life totals and change counters beside the
//! new targets. Those effects ask nothing. They commit with the answer, so a
//! rebuild of the question does not evaluate them again (rule 608.2c).
//!
//! Work: linear in the legal targets of the object.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefinition, RetargetChange, RetargetControl, RetargetRule, TargetPredicate,
};
use vizier_core::{ObjectId, PlayerId};

use super::command::{
    BoundaryPlan, InitialMutation, InitialPlan, ResolutionAnswers, ResolutionDecision, faulted,
};
use super::evaluator::ProgramEffect;
use super::in_flight::{InFlightStage, InFlightSubject};
use super::query::AbilityTargetQueries;
use super::resolve::{StagedSpellPrelude, start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTargetGroup, Target};
use crate::state::{
    GameInt, MagicEventKind, ObjectReference, ObjectRole, RulesSource, SpellState,
    StackAbilityState, StackChoices, TargetRef, ZoneChangeRequest,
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

/// The parts of the effect, and what the resolving ability adds to them.
struct Request<'a> {
    controller: PlayerId,
    target: &'a ObjectReference,
    chooser: Option<PlayerId>,
    rule: RetargetRule,
    named: Option<&'a ObjectReference>,
    /// The X-defining form changes a target only if it is "you" (115.7a).
    player_only_x: bool,
}

/// One target of the object, by group and position.
#[derive(Clone, Copy)]
struct Slot {
    group: usize,
    position: usize,
}

/// What the answer of the chooser changes.
enum Change {
    /// No target can change.
    Nothing,
    /// Each selected group takes its selection; an empty one keeps (115.7d).
    Each,
    /// Every offered group takes its selection, or no group does (115.7a).
    All,
    /// One of these targets becomes the named one (115.7b).
    One { slots: Vec<Slot>, named: TargetRef },
}

pub(super) struct ReassignmentContext {
    pub(super) chooser: PlayerId,
    /// The spell that the chooser takes first, and who controls it now.
    taken: Option<(ObjectId, PlayerId)>,
    target: Option<ObjectId>,
    before: StackChoices,
    pub(super) groups: Vec<PendingTargetGroup>,
    pub(super) base_choices: StackChoices,
    is_ability: bool,
    change: Change,
}

/// The one change of targets, and the effects that resolve after it.
pub(super) struct Sequence {
    retarget: ProgramEffect,
    beside: Vec<ProgramEffect>,
}

/// `None` if the first effect is not a change of targets, or a later one is an
/// effect that this module cannot commit with it.
pub(super) fn sequence(mut effects: Vec<ProgramEffect>) -> Option<Sequence> {
    if !matches!(
        effects.first(),
        Some(ProgramEffect::RetargetStackObject { .. })
    ) {
        return None;
    }
    let retarget = effects.remove(0);
    effects
        .iter()
        .all(allowed_after_change)
        .then_some(Sequence {
            retarget,
            beside: effects,
        })
}

/// The effects that commit with a change of targets (rule 608.2c).
fn allowed_after_change(effect: &ProgramEffect) -> bool {
    matches!(
        effect,
        ProgramEffect::CounterChange { .. }
            | ProgramEffect::LifeChange { .. }
            | ProgramEffect::Proposal(
                crate::state::EvaluatedProposal::CounterChange { .. }
                    | crate::state::EvaluatedProposal::CounterChangeBatch { .. }
                    | crate::state::EvaluatedProposal::LifeChange { .. }
                    | crate::state::EvaluatedProposal::Draw { .. }
            )
    )
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    sequence: Sequence,
) -> MagicOutcome {
    let Some(ObjectRole::Spell(spell)) = engine
        .state
        .objects()
        .get(stack_object)
        .map(|object| object.role.clone())
    else {
        return faulted(EngineFault::StackObject);
    };
    let Some(context) =
        context_for_effect(engine, spell.controller, &sequence.retarget, false, false)
    else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if context.groups.is_empty() {
        finish(engine, meta, stack_object, &context, None, sequence.beside)
    } else if let Some(change) = context.take_control() {
        pause_after_control(engine, meta, stack_object, context, change)
    } else {
        engine.suspend_spell_resolution_for_targets(
            meta,
            stack_object,
            context.chooser,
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
    let [effect @ ProgramEffect::RetargetStackObject { .. }] = effects else {
        return None;
    };
    let Some(context) = context_for_effect(
        engine,
        ability.controller,
        effect,
        target_is_player_only(definition),
        true,
    ) else {
        return Some(faulted(EngineFault::ProgramEvaluation));
    };
    Some(if context.groups.is_empty() {
        finish(engine, meta, stack_object, &context, None, Vec::new())
    } else {
        engine.suspend_resolution_ability_for_targets(
            meta,
            stack_object,
            context.chooser,
            context.groups,
            context.base_choices,
        )
    })
}

pub(super) fn current_target_context(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(Vec<PendingTargetGroup>, StackChoices)> {
    let (context, _) = context(engine, stack_object)?;
    Some((context.groups, context.base_choices))
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<&StackChoices>,
) -> MagicOutcome {
    let Some((context, beside)) = context(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    finish(engine, meta, stack_object, &context, selected, beside)
}

/// The change that the resolving object asks for, and the effects beside it.
fn context(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(ReassignmentContext, Vec<ProgramEffect>)> {
    let role = engine.state.objects().get(stack_object)?.role.clone();
    match role {
        ObjectRole::Spell(effect_spell) => {
            let sequence = sequence(spell_effects(engine, stack_object, &effect_spell)?)?;
            let context = context_for_effect(
                engine,
                effect_spell.controller,
                &sequence.retarget,
                false,
                false,
            )?;
            Some((context, sequence.beside))
        }
        ObjectRole::StackAbility(ability) => {
            let definition = engine.pack.catalog().ability(ability.definition)?;
            let effect = reassignment_effect_for_ability(engine, &ability, definition)?;
            let context = context_for_effect(
                engine,
                ability.controller,
                &effect,
                target_is_player_only(definition),
                true,
            )?;
            Some((context, Vec::new()))
        }
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
}

/// The choice of one change that waits in a sequence of effects.
pub(super) fn instruction_context(
    engine: &MagicEngine,
    request: &crate::state::RetargetInstruction,
) -> Option<ReassignmentContext> {
    context_for_request(
        engine,
        &Request {
            controller: request.controller,
            target: &request.target,
            chooser: request.chooser,
            rule: request.rule,
            named: request.named.as_ref(),
            player_only_x: false,
        },
        false,
    )
}

fn context_for_effect(
    engine: &MagicEngine,
    controller: PlayerId,
    effect: &ProgramEffect,
    player_only_x: bool,
    is_ability: bool,
) -> Option<ReassignmentContext> {
    let ProgramEffect::RetargetStackObject {
        target,
        chooser,
        rule,
        named,
    } = effect
    else {
        return None;
    };
    let request = Request {
        controller,
        target,
        chooser: *chooser,
        rule: *rule,
        named: named.as_ref(),
        player_only_x,
    };
    context_for_request(engine, &request, is_ability)
}

fn context_for_request(
    engine: &MagicEngine,
    request: &Request<'_>,
    is_ability: bool,
) -> Option<ReassignmentContext> {
    let chooser = request.chooser.unwrap_or(request.controller);
    let nothing = ReassignmentContext {
        chooser,
        taken: None,
        target: None,
        before: StackChoices::default(),
        groups: Vec::new(),
        base_choices: StackChoices::default(),
        is_ability,
        change: Change::Nothing,
    };
    // An object that left the stack keeps no target to change.
    let ObjectReference::Live(target) = request.target else {
        return Some(nothing);
    };
    let spell = match engine
        .state
        .objects()
        .get(*target)
        .map(|object| &object.role)
    {
        Some(ObjectRole::Spell(_)) => true,
        Some(ObjectRole::StackAbility(_)) => false,
        Some(
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. },
        )
        | None => return Some(nothing),
    };
    let controller = engine.rules_query().controller(*target)?;
    // The new targets are those that the new controller can target.
    let changes_controller =
        matches!(request.rule.control, RetargetControl::Taken) && spell && controller != chooser;
    let (owner, taken) = if changes_controller {
        (chooser, Some((*target, controller)))
    } else {
        (controller, None)
    };
    let (payload, mut groups, base_choices) =
        super::copy_spell::offered_targets(engine, owner, request.target)?;
    let before = payload.choices().clone();
    // An object on the stack cannot target itself (rule 115.5).
    for group in &mut groups {
        group
            .legal_targets
            .retain(|candidate| *candidate != Target::Object(*target));
    }
    if request.player_only_x
        && !before
            .targets()
            .any(|target| *target == TargetRef::Player(request.controller))
    {
        return Some(nothing);
    }
    if request.rule.players_only {
        for group in &mut groups {
            group
                .legal_targets
                .retain(|candidate| matches!(candidate, Target::Player(_)));
        }
    }
    if request.rule.creatures_only {
        // "The target" is one target (rule 115.7a).
        if before.targets().count() != 1 {
            return Some(nothing);
        }
        let creature = engine.pack.creature_type();
        // "Other than this creature" names it (rule 115.7a).
        let excluded = match request.named {
            Some(ObjectReference::Live(object)) => Some(*object),
            Some(ObjectReference::LastKnown(_)) | None => None,
        };
        for group in &mut groups {
            group.legal_targets.retain(|candidate| {
                matches!(candidate, Target::Object(object)
                    if Some(*object) != excluded
                        && super::query::object_has_type(engine.rules_query(), *object, creature))
            });
        }
    }
    let change = match request.rule.change {
        RetargetChange::MayKeep => {
            keep_places(&mut groups, &before)?;
            for group in &mut groups {
                // A group of several targets is chosen again as a whole.
                if group.maximum == 1 {
                    group.minimum = 0;
                }
            }
            Change::Each
        }
        RetargetChange::All => {
            keep_places(&mut groups, &before)?;
            change_all(&mut groups, &before, request.rule.may_decline)
        }
        RetargetChange::One => {
            let ObjectReference::Live(named) = request.named? else {
                return Some(nothing);
            };
            change_one(
                &mut groups,
                &before,
                TargetRef::Object(*named),
                request.rule.may_decline,
            )
        }
    };
    Some(ReassignmentContext {
        chooser,
        taken,
        target: Some(*target),
        before,
        groups,
        base_choices,
        is_ability,
        change,
    })
}

impl ReassignmentContext {
    /// The events of the answer, or `None` for a bad answer.
    pub(super) fn changes(&self, selected: Option<&StackChoices>) -> Option<Vec<MagicEventKind>> {
        let choices = changed_choices(self, selected)?;
        let mut events: Vec<_> = self.take_control().into_iter().collect();
        if let Some(target) = self.target
            && choices != self.before
        {
            events.push(MagicEventKind::StackChoicesChanged {
                object: target,
                before: Box::new(self.before.clone()),
                after: Box::new(choices),
            });
        }
        Some(events)
    }

    pub(super) fn take_control(&self) -> Option<MagicEventKind> {
        self.taken
            .map(|(object, before)| MagicEventKind::SpellControllerChanged {
                object,
                before,
                after: self.chooser,
            })
    }
}

/// Ask for the new targets with the control already changed (rule 608.2c).
fn pause_after_control(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    context: ReassignmentContext,
    change: MagicEventKind,
) -> MagicOutcome {
    engine.commit_resolution_pause_initial(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        InitialPlan {
            mutations: vec![InitialMutation::Events(vec![
                start_resolving(engine, stack_object),
                change,
            ])],
            ..InitialPlan::default()
        },
        ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(stack_object),
            player: context.chooser,
            stage: InFlightStage::Targets {
                groups: context.groups,
                choices: context.base_choices,
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    )
}

/// The targets that one group of the object now has.
fn current<'a>(before: &'a StackChoices, group: &PendingTargetGroup) -> &'a [TargetRef] {
    before
        .target_groups
        .iter()
        .find(|chosen| chosen.restriction.0 == group.id)
        .map_or(&[], |chosen| chosen.targets.as_slice())
}

/// Each new set names as many targets as the group now has (rule 115.7a).
/// Targets keep their places, so a division stays with its place (115.7f).
/// A group that chose no target has none to change.
fn keep_places(groups: &mut Vec<PendingTargetGroup>, before: &StackChoices) -> Option<()> {
    groups.retain(|group| !current(before, group).is_empty());
    for group in groups.iter_mut() {
        let held = u32::try_from(current(before, group).len()).ok()?;
        group.maximum = held;
        group.minimum = group.minimum.min(held);
        group.ordered |= held > 1;
    }
    Some(())
}

/// Each target changes to another legal target, or none does (rule 115.7a).
/// A new set can name an old target of the group in another place: only the
/// final set is judged (rule 115.7e).
fn change_all(
    groups: &mut Vec<PendingTargetGroup>,
    before: &StackChoices,
    may_decline: bool,
) -> Change {
    let mut possible = true;
    for group in groups.iter_mut() {
        let original = current(before, group);
        let held = group.maximum;
        if held == 1 {
            group.legal_targets.retain(|candidate| {
                !original.contains(&super::actions::target_reference(*candidate))
            });
        }
        possible &= u32::try_from(group.legal_targets.len()).is_ok_and(|n| n >= held);
        group.minimum = if may_decline { 0 } else { held };
    }
    if !possible {
        groups.clear();
        return Change::Nothing;
    }
    Change::All
}

/// The chooser picks which current target becomes the named one. The new
/// target must be legal where it goes (rule 115.7b).
fn change_one(
    groups: &mut Vec<PendingTargetGroup>,
    before: &StackChoices,
    named: TargetRef,
    may_decline: bool,
) -> Change {
    let mut slots = Vec::new();
    let mut offered = Vec::new();
    let mut id = None;
    for group in groups.iter() {
        let original = current(before, group);
        let legal = group
            .legal_targets
            .iter()
            .any(|candidate| super::actions::target_reference(*candidate) == named);
        if !legal || original.contains(&named) {
            continue;
        }
        let Some(index) = before
            .target_groups
            .iter()
            .position(|chosen| chosen.restriction.0 == group.id)
        else {
            continue;
        };
        id.get_or_insert(group.id);
        for (position, target) in original.iter().enumerate() {
            slots.push(Slot {
                group: index,
                position,
            });
            let candidate = match target {
                TargetRef::Player(player) => Target::Player(*player),
                TargetRef::Object(object) => Target::Object(*object),
                TargetRef::Team(_) => continue,
            };
            if !offered.contains(&candidate) {
                offered.push(candidate);
            }
        }
    }
    groups.clear();
    let Some(id) = id else {
        return Change::Nothing;
    };
    // With one target that can change and no "may", there is no choice.
    if may_decline || offered.len() > 1 {
        groups.push(PendingTargetGroup {
            id,
            minimum: u32::from(!may_decline),
            maximum: 1,
            ordered: false,
            allow_repeated: false,
            legal_targets: offered,
            candidate_partitions: Vec::new(),
            relations: Vec::new(),
        });
    }
    Change::One { slots, named }
}

/// The choices of the object after the answer, or `None` for a bad answer.
fn changed_choices(
    context: &ReassignmentContext,
    selected: Option<&StackChoices>,
) -> Option<StackChoices> {
    let mut choices = context.before.clone();
    if selected.is_some_and(|selected| selected.target_groups.len() != context.groups.len()) {
        return None;
    }
    let answers = selected.map_or(&[][..], |selected| selected.target_groups.as_slice());
    match &context.change {
        Change::Nothing => {}
        Change::Each | Change::All => {
            let declined = matches!(context.change, Change::All)
                && answers.iter().any(|group| group.targets.is_empty());
            for answer in answers
                .iter()
                .filter(|group| !declined && !group.targets.is_empty())
            {
                let original = choices
                    .target_groups
                    .iter_mut()
                    .find(|group| group.restriction == answer.restriction)?;
                if original.targets.len() != answer.targets.len()
                    || (matches!(context.change, Change::All)
                        && original
                            .targets
                            .iter()
                            .zip(&answer.targets)
                            .any(|(old, new)| old == new))
                {
                    return None;
                }
                original.targets.clone_from(&answer.targets);
            }
        }
        Change::One { slots, named } => {
            let picked = answers.iter().flat_map(|group| &group.targets).next();
            let target_at = |slot: &Slot| {
                context
                    .before
                    .target_groups
                    .get(slot.group)
                    .and_then(|group| group.targets.get(slot.position))
            };
            let slot = match picked {
                Some(picked) => slots.iter().find(|slot| target_at(slot) == Some(picked)),
                // Without a question, the one candidate changes.
                None if context.groups.is_empty() => slots.first(),
                None => None,
            };
            if let Some(slot) = slot {
                *choices
                    .target_groups
                    .get_mut(slot.group)?
                    .targets
                    .get_mut(slot.position)? = named.clone();
            }
        }
    }
    Some(choices)
}

fn spell_effects(
    engine: &MagicEngine,
    stack_object: ObjectId,
    spell: &SpellState,
) -> Option<Vec<ProgramEffect>> {
    let ability = engine.spell_ability(stack_object)?;
    let (program, verification) = engine.pack.verified_program(spell.program)?;
    let parameters =
        super::resolve::spell_program_inputs(program, ability, &spell.choices, spell.controller)?;
    let queries = AbilityTargetQueries {
        observation: crate::game::query::TargetObservation::default(),
        query: engine.rules_query(),
        ability: ability.id,
        // The targets of a modal spell are those of its chosen mode.
        groups: super::triggers::selected_mode_targets(ability, &spell.choices)
            .unwrap_or(&ability.targets),
        choices: &spell.choices,
        source_controller: spell.controller,
        source: ObjectReference::Live(stack_object),
        variables: Some(&spell.choices.variables),
        settled: None,
    };
    super::evaluator::evaluate_verified(
        &queries,
        engine.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .ok()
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

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    context: &ReassignmentContext,
    selected: Option<&StackChoices>,
    beside: Vec<ProgramEffect>,
) -> MagicOutcome {
    let Some(mut after) = context.changes(selected) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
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
    if !beside.is_empty() {
        return finish_with_effects(engine, meta, stack_object, after, beside);
    }
    after.push(stop_resolving(engine, stack_object));
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            // A pause after a change of control already marked the object.
            before: engine
                .rules_query()
                .resolution_reference(stack_object)
                .is_none_or(|reference| {
                    engine.active_flow().stack.resolving.as_ref() != Some(&reference)
                })
                .then(|| start_resolving(engine, stack_object))
                .into_iter()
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
            zone_change_batches: vec![vec![stack_exit]],
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}

/// Commit the new targets with the other effects of the resolving spell.
fn finish_with_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    changed: Vec<MagicEventKind>,
    beside: Vec<ProgramEffect>,
) -> MagicOutcome {
    let Some(ObjectRole::Spell(spell)) = engine
        .state
        .objects()
        .get(stack_object)
        .map(|object| object.role.clone())
    else {
        return faulted(EngineFault::StackObject);
    };
    let prelude = StagedSpellPrelude {
        mutations: changed,
        ..StagedSpellPrelude::default()
    };
    engine.resolve_staged_program_spell(meta, stack_object, &spell, beside, prelude)
}
