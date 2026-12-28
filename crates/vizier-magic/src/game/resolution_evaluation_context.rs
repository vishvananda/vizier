//! Bind the shared interpreter and planners to the actual resolving object role.

use crate::game::evaluator::EvaluationContinuationExt as _;
use vizier_content_magic::{AbilityDefinition, ProgramId};
use vizier_core::{ObjectId, PlayerId};

use crate::game::command::BoundaryPlan;
use crate::game::evaluator::{
    ProgramEffect,
    sequence::{Chunk, Stop},
};
use crate::game::query::{AbilityTargetQueries, RulesQuery};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    EvaluatedProposal, EvaluatedZoneMove, ObjectReference, ObjectRole, ProgramEvaluation,
    SpellState, StackAbilityState, TargetRef,
};

/// The object that a slice ending in an arrival effect waits to see move.
fn arrival_of(chunk: &Chunk) -> Option<TargetRef> {
    if chunk.complete || chunk.stop != Stop::Effect {
        return None;
    }
    match chunk.effects.last() {
        Some(ProgramEffect::EntryContinuousEffect { movement, .. }) => {
            Some(movement.target.clone())
        }
        Some(_) | None => None,
    }
}

pub(super) enum Context<'a> {
    Ability(AbilityView<'a>),
    Inherent {
        ability: &'a crate::state::InherentAbilityState,
        program: ProgramId,
    },
    Spell {
        object: ObjectId,
        spell: &'a SpellState,
        definition: vizier_content_magic::AbilityDefId,
    },
}

/// Borrow live reducer state. Only a retired ability needs an executing copy
/// whose information references can differ from its immutable snapshot.
pub(super) enum AbilityView<'a> {
    Live(&'a StackAbilityState),
    Retired(Box<StackAbilityState>),
}

impl std::ops::Deref for AbilityView<'_> {
    type Target = StackAbilityState;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Live(ability) => ability,
            Self::Retired(ability) => ability,
        }
    }
}

impl<'a> Context<'a> {
    pub(super) fn load(query: RulesQuery<'a>, object: ObjectId) -> Result<Self, EngineFault> {
        let state = query
            .resolution_object(object)
            .ok_or(EngineFault::StackObject)?;
        match &state.role {
            ObjectRole::StackAbility(_) => Ok(Self::Ability(
                match query
                    .resolution_ability(object)
                    .ok_or(EngineFault::StackObject)?
                {
                    std::borrow::Cow::Borrowed(ability) => AbilityView::Live(ability),
                    std::borrow::Cow::Owned(ability) => AbilityView::Retired(Box::new(ability)),
                },
            )),
            ObjectRole::InherentAbility(ability) => Ok(Self::Inherent {
                ability,
                program: crate::game::initiative::program(query, ability.kind)?,
            }),
            ObjectRole::Spell(spell) => {
                let face = state
                    .representation
                    .card_like()
                    .ok_or(EngineFault::SpellDefinition)?
                    .face
                    .face;
                let definition = query
                    .pack
                    .spell_ability_of_face(face)
                    .ok_or(EngineFault::AbilityDefinition)?
                    .id;
                Ok(Self::Spell {
                    object,
                    spell,
                    definition,
                })
            }
            _ => Err(EngineFault::StackObject),
        }
    }

    /// Whether the ability asks for a sacrifice as it resolves. Its own owner
    /// runs it, without the instruction cursor.
    pub(super) fn asks_sacrifice(&self, engine: &MagicEngine) -> bool {
        let Self::Ability(ability) = self else {
            return false;
        };
        engine
            .pack
            .catalog()
            .ability(ability.definition)
            .is_some_and(|definition| definition.resolution_sacrifice.is_some())
    }

    pub(super) fn program(&self) -> ProgramId {
        match self {
            Self::Ability(ability) => ability.program,
            Self::Inherent { program, .. } => *program,
            Self::Spell { spell, .. } => spell.program,
        }
    }

    pub(super) fn controller(&self) -> PlayerId {
        match self {
            Self::Ability(ability) => ability.controller,
            Self::Inherent { ability, .. } => ability.controller,
            Self::Spell { spell, .. } => spell.controller,
        }
    }

    pub(super) fn source(
        &self,
        query: RulesQuery<'_>,
        object: ObjectId,
    ) -> Result<ObjectReference, EngineFault> {
        match self {
            Self::Ability(ability) => Ok(ability.source.clone()),
            Self::Inherent { .. } | Self::Spell { .. } => query
                .resolution_reference(object)
                .ok_or(EngineFault::StackObject),
        }
    }

    pub(super) fn new_evaluation(
        &self,
        query: RulesQuery<'_>,
    ) -> Result<ProgramEvaluation, EngineFault> {
        if let Self::Inherent { ability, program } = self {
            return crate::game::initiative::new_evaluation(query, ability, *program);
        }
        if let Some(ordinal) = super::modal::first(query, self) {
            return super::modal::new(query, self, ordinal);
        }
        let Self::Spell {
            object,
            spell,
            definition,
        } = self
        else {
            let Self::Ability(ability) = self else {
                unreachable!()
            };
            return crate::game::triggers::new_stack_evaluation(query, ability);
        };
        let definition = query
            .pack
            .catalog()
            .ability(*definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        let (program, report) = query
            .pack
            .verified_program(spell.program)
            .ok_or(EngineFault::AbilityProgram)?;
        let local_choices;
        let choices = if spell.choices.splices().is_empty() {
            &spell.choices
        } else {
            local_choices = super::modal::mode_choices(&spell.choices, 0, definition.targets.len())
                .ok_or(EngineFault::ProgramEvaluation)?;
            &local_choices
        };
        let parameters = crate::game::resolve::spell_program_inputs_for_source(
            program,
            definition,
            choices,
            spell.controller,
            &query
                .resolution_reference(*object)
                .ok_or(EngineFault::StackObject)?,
        )
        .ok_or(EngineFault::ProgramEvaluation)?;
        Ok(ProgramEvaluation {
            caller: None,
            splice_ordinal: None,
            mode_ordinal: None,
            completed_mode_credit: 0,
            clash_replenished_work: 0,
            completed_vote: None,
            entry_copy_answers: Vec::new(),
            awaits_discard_placement: false,
            program: spell.program,
            continuation: crate::state::EvaluationContinuation::new(
                program,
                parameters,
                report.register_count,
                report.worst_case_work,
            )
            .map_err(|_| EngineFault::ProgramEvaluation)?,
            requests: std::collections::VecDeque::new(),
        })
    }

    /// The next instructions up to one that has an effect. An effect that
    /// begins with an arrival comes with the move of that arrival (rule
    /// 611.2e): it names the object that the move makes, so it can neither
    /// be committed before the move nor be left out of an entry that waits.
    /// Only a move of that one object joins it. Every other step keeps its
    /// own slice.
    pub(super) fn resume(
        &self,
        query: RulesQuery<'_>,
        object: ObjectId,
        evaluation: &mut ProgramEvaluation,
        work: u64,
    ) -> Result<Chunk, EngineFault> {
        // Only an effect of an arrival can send the slice back, so no other
        // program pays for the copy.
        let before = query
            .pack
            .creates_arrival_effects(evaluation.program)
            .then(|| evaluation.clone());
        let mut chunk = self.resume_one(query, object, evaluation, work)?;
        let Some(arrival) = arrival_of(&chunk) else {
            return Ok(chunk);
        };
        // The slice does not end between the two.
        let mut ahead = evaluation.clone();
        let mut effects = Vec::new();
        loop {
            let next = self.resume_one(query, object, &mut ahead, u64::MAX)?;
            let moves = matches!(
                next.effects.as_slice(),
                [ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(
                    EvaluatedZoneMove { target, .. },
                )) | ProgramEffect::RelocateObject { target, .. }] if *target == arrival
            ) || matches!(
                next.effects.as_slice(),
                [ProgramEffect::Proposal(EvaluatedProposal::ZoneMoveBatch { moves })]
                    if moves.iter().any(|movement| movement.target == arrival)
            ) || matches!(
                next.effects.as_slice(),
                [ProgramEffect::MoveObjectsWithResult { objects, .. }]
                    if objects.iter().any(|object| matches!(
                        (object, &arrival),
                        (ObjectReference::Live(moved), TargetRef::Object(entering))
                            if moved == entering
                    ))
            );
            // The members of a set have their arrival effects one by one.
            let again = !next.complete && arrival_of(&next).is_some();
            if !moves && !again {
                return Ok(chunk);
            }
            effects.extend(next.effects);
            if moves {
                // A set has one arrival effect for each member, so the whole
                // can cost more than this slice has. Then the next slice
                // evaluates it from the start.
                if let Some(before) = before {
                    let required = before
                        .continuation
                        .state
                        .remaining_work
                        .saturating_sub(ahead.continuation.state.remaining_work);
                    if required > work {
                        *evaluation = before;
                        chunk.effects.clear();
                        chunk.complete = false;
                        chunk.fizzled = false;
                        chunk.stop = Stop::Work { required };
                        return Ok(chunk);
                    }
                }
                chunk.effects.extend(effects);
                chunk.complete = next.complete;
                chunk.fizzled = next.fizzled;
                chunk.stop = next.stop;
                *evaluation = ahead;
                return Ok(chunk);
            }
        }
    }

    fn resume_one(
        &self,
        query: RulesQuery<'_>,
        object: ObjectId,
        evaluation: &mut ProgramEvaluation,
        work: u64,
    ) -> Result<Chunk, EngineFault> {
        if evaluation.splice_ordinal.is_some() {
            return super::splice::resume(query, object, self, evaluation, work);
        }
        if evaluation.mode_ordinal.is_some() {
            return super::modal::resume(query, object, self, evaluation, work);
        }
        match self {
            Self::Inherent { program, .. } => {
                if evaluation.program != *program {
                    return Err(EngineFault::AbilityProgram);
                }
                let (program, _) = query
                    .pack
                    .verified_program(*program)
                    .ok_or(EngineFault::AbilityProgram)?;
                evaluation
                    .continuation
                    .resume(
                        &query,
                        query.pack.ruleset(),
                        program,
                        crate::game::evaluator::sequence::Mode::SliceUntilEffect { work },
                    )
                    .map_err(|_| EngineFault::ProgramEvaluation)
            }
            Self::Ability(ability) => {
                let settled = super::settled::settled(query, object, self, 0);
                crate::game::triggers::resume_stack_evaluation(
                    query, ability, evaluation, work, settled,
                )
            }
            Self::Spell {
                spell, definition, ..
            } => {
                if evaluation.program != spell.program {
                    return Err(EngineFault::AbilityProgram);
                }
                let definition = query
                    .pack
                    .catalog()
                    .ability(*definition)
                    .ok_or(EngineFault::AbilityDefinition)?;
                let (program, _) = query
                    .pack
                    .verified_program(evaluation.program)
                    .ok_or(EngineFault::AbilityProgram)?;
                let source = self.source(query, object)?;
                let mut bound = (*spell).clone();
                if !spell.choices.splices().is_empty() {
                    bound.choices =
                        super::modal::mode_choices(&spell.choices, 0, definition.targets.len())
                            .ok_or(EngineFault::ProgramEvaluation)?;
                }
                let mut queries = spell_queries(query, definition, &bound, source.clone());
                queries.settled = super::settled::settled(query, object, self, 0);
                let mut chunk = evaluation
                    .continuation
                    .resume(
                        &queries,
                        query.pack.ruleset(),
                        program,
                        crate::game::evaluator::sequence::Mode::SliceUntilEffect { work },
                    )
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
                crate::game::text_words::program_effects(query, &source, &mut chunk.effects);
                Ok(chunk)
            }
        }
    }

    pub(super) fn plan_evaluation(
        &self,
        view: &MagicEngine,
        object: ObjectId,
        evaluation: &ProgramEvaluation,
        mut effects: Vec<ProgramEffect>,
        finalize: bool,
    ) -> Result<BoundaryPlan, EngineFault> {
        for effect in &mut effects {
            if let ProgramEffect::CreateContinuousEffect { resolution, .. }
            | ProgramEffect::EntryContinuousEffect { resolution, .. }
            | ProgramEffect::AttachmentContinuousEffect { resolution, .. } = effect
            {
                *resolution = Some(evaluation.program);
            }
        }
        if let Some(ordinal) = evaluation.splice_ordinal {
            let Self::Spell { spell, .. } = self else {
                return Err(EngineFault::AbilityProgram);
            };
            let (definition, choices) = super::splice::selected(view.rules_query(), self, ordinal)
                .ok_or(EngineFault::AbilityDefinition)?;
            let mut bound = (*spell).clone();
            bound.program = evaluation.program;
            bound.choices = choices;
            return Context::Spell {
                object,
                spell: &bound,
                definition: definition.id,
            }
            .plan(view, object, effects, finalize);
        }
        match self {
            Self::Inherent { .. } => self.plan(view, object, effects, finalize),
            Self::Ability(ability) => {
                let mut bound = (**ability).clone();
                bound.program = evaluation.program;
                Context::Ability(AbilityView::Live(&bound)).plan(view, object, effects, finalize)
            }
            Self::Spell {
                spell, definition, ..
            } => {
                let mut bound = (**spell).clone();
                bound.program = evaluation.program;
                Context::Spell {
                    object,
                    spell: &bound,
                    definition: *definition,
                }
                .plan(view, object, effects, finalize)
            }
        }
    }

    pub(super) fn plan(
        &self,
        view: &MagicEngine,
        object: ObjectId,
        effects: Vec<ProgramEffect>,
        finalize: bool,
    ) -> Result<BoundaryPlan, EngineFault> {
        match self {
            Self::Inherent { .. } => {
                crate::game::initiative::plan_chunk(view, object, effects, finalize)
            }
            Self::Ability(ability) => crate::game::triggers::plan_evaluated_chunk(
                view,
                &view
                    .rules_query()
                    .resolution_reference(object)
                    .ok_or(EngineFault::StackObject)?,
                ability,
                effects,
                finalize,
            ),
            Self::Spell { spell, .. } => {
                let mut plan = view.plan_spell_effects(object, spell, effects)?;
                let source = self.source(view.rules_query(), object)?;
                // The instruction cursor has staged earlier modifiers and
                // counters. A fight's two sources deal the damage (701.14a),
                // independently of any recipients of spell damage.
                if plan.fight_after_modifier.is_some() || !plan.from_each_after_modifier.is_empty()
                {
                    return Err(EngineFault::InvalidResolutionEffect);
                }
                match crate::game::trigger_damage::resolve_assignments(
                    view,
                    &source,
                    std::mem::take(&mut plan.recipients),
                    std::mem::take(&mut plan.source_assignments),
                )? {
                    crate::game::prevention::DamageResolution::Complete { damage, mutations } => {
                        plan.mutations.extend(mutations);
                        plan.mutations
                            .extend(damage.map(crate::state::MagicEventKind::DamageDealt));
                    }
                    crate::game::prevention::DamageResolution::Choice(_) => {
                        return Err(EngineFault::InvalidResolutionEffect);
                    }
                }
                view.staged_spell_boundary(
                    object,
                    plan,
                    crate::game::resolve::StagedSpellPrelude::default(),
                    finalize,
                )
            }
        }
    }
}

pub(in crate::game) fn spell_queries<'a>(
    query: RulesQuery<'a>,
    definition: &'a AbilityDefinition,
    spell: &'a SpellState,
    source: ObjectReference,
) -> AbilityTargetQueries<'a> {
    let targets = spell
        .choices
        .modes
        .first()
        .and_then(|selected| {
            definition
                .mode_choice
                .as_ref()?
                .modes
                .iter()
                .find(|mode| mode.ordinal == selected.0)
        })
        .map_or(definition.targets.as_slice(), |mode| {
            mode.targets.as_slice()
        });
    AbilityTargetQueries {
        observation: crate::game::query::TargetObservation::default(),
        query,
        ability: definition.id,
        groups: targets,
        choices: &spell.choices,
        source_controller: spell.controller,
        source,
        variables: Some(&spell.choices.variables),
        settled: None,
    }
}

/// CR 608.2b checks the complete invocation, including every chosen mode and
/// splice, before evaluating any of its component programs.
pub(in crate::game) fn all_spell_targets_illegal(
    query: RulesQuery<'_>,
    object: ObjectId,
    spell: &SpellState,
    definition: &AbilityDefinition,
) -> bool {
    let context = Context::Spell {
        object,
        spell,
        definition: definition.id,
    };
    super::splice::all_targets_illegal(query, object, &context)
        .or_else(|| super::modal::all_targets_illegal(query, object, &context))
        .unwrap_or_else(|| {
            spell_queries(query, definition, spell, ObjectReference::Live(object))
                .all_selected_targets_illegal()
        })
}

/// Evaluate the authenticated first instruction without applying its zone batch.
pub(in crate::game) fn rebuild_milled_selection(
    engine: &MagicEngine,
    stack: ObjectId,
    player: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    use crate::game::evaluator::CoreActionEffect;

    let invalid = EngineFault::InvalidInFlightCursor;
    let query = engine.rules_query();
    let context = Context::load(query, stack)?;
    if context.controller() != player {
        return Err(invalid);
    }
    let mut evaluation = context.new_evaluation(query)?;
    if !crate::game::milled_card_selection::owns(engine, &evaluation) {
        return Err(invalid);
    }
    let chunk = context.resume(query, stack, &mut evaluation, u64::MAX)?;
    if chunk.complete
        || chunk.fizzled
        || !matches!(chunk.effects.as_slice(),
            [ProgramEffect::CoreAction(CoreActionEffect::MillAllThenReturnEvenCreature {
                player: chooser, count: _,
            })] if *chooser == player)
    {
        return Err(invalid);
    }
    Ok(evaluation)
}

/// Rebuild the typed suffix at the attack trigger's already committed prefix.
pub(in crate::game) fn rebuild_crafted_attack(
    engine: &MagicEngine,
    stack: ObjectId,
    controller: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    let invalid = EngineFault::InvalidInFlightCursor;
    let query = engine.rules_query();
    let context = Context::load(query, stack)?;
    if !query.is_resolving_object(stack) || context.controller() != controller {
        return Err(invalid);
    }
    let mut evaluation = super::simultaneous_sacrifice::initial(engine, stack)?;
    if !crate::game::crafted_attack_selection::owns(engine, &evaluation)
        || !matches!(
            evaluation.requests.pop_front(),
            Some(crate::state::EvaluationRequest::SimultaneousSacrifice(_))
        )
        || !evaluation.requests.is_empty()
    {
        return Err(invalid);
    }
    Ok(evaluation)
}

pub(in crate::game) fn rebuild_crafted_attack_offer(
    engine: &MagicEngine,
    stack: ObjectId,
    evaluation: &mut ProgramEvaluation,
) -> Result<Vec<ProgramEffect>, EngineFault> {
    let query = engine.rules_query();
    let context = Context::load(query, stack)?;
    let chunk = context.resume(query, stack, evaluation, u64::MAX)?;
    if chunk.complete || chunk.fizzled {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(chunk.effects)
}
