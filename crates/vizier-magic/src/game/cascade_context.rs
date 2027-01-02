//! Resolve an exile/cast procedure from either a spell or a stack ability.
use super::super::{EngineFault, MagicEngine};
use crate::state::{ObjectReference, ObjectRole, SpellState, StackChoices};
use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};

pub(super) struct Context<'a> {
    pub(super) object: ObjectId,
    pub(super) controller: PlayerId,
    pub(super) source: ObjectReference,
    pub(super) choices: &'a StackChoices,
    pub(super) program: ProgramId,
    pub(super) spell: Option<&'a SpellState>,
}

pub(super) fn load(engine: &MagicEngine, object: ObjectId) -> Option<Context<'_>> {
    let mut context = match &engine.state.active_object(object)?.role {
        ObjectRole::StackAbility(ability) => Some(Context {
            object,
            controller: ability.controller,
            source: ability.source.clone(),
            choices: &ability.choices,
            program: ability.program,
            spell: None,
        }),
        ObjectRole::Spell(spell) => Some(Context {
            object,
            controller: spell.controller,
            source: ObjectReference::Live(object),
            choices: &spell.choices,
            program: spell.program,
            spell: Some(spell),
        }),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }?;
    if let Some(request) = super::super::resolution_evaluation::discover_instruction(engine)
        && engine
            .in_flight
            .as_ref()
            .and_then(|cursor| cursor.evaluation.as_ref())
            .is_some_and(|evaluation| evaluation.program == context.program)
        && (engine.active_flow().stack.live_resolving() == Some(object)
            || engine
                .in_flight
                .as_ref()
                .is_some_and(|cursor| cursor.subject.object_opt() == Some(object)))
    {
        context.controller = request.player;
    }
    Some(context)
}

pub(super) fn finish(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<super::super::command::InitialPlan, EngineFault> {
    let context = super::ability(engine, object).ok_or(EngineFault::StackObject)?;
    if super::super::resolution_evaluation::discover_evaluation(engine).is_some() {
        if context.choices.ordered_objects.is_empty() {
            return Ok(super::super::command::InitialPlan::default());
        }
        let before = context.choices.clone();
        let mut after = before.clone();
        after.ordered_objects.clear();
        return Ok(super::super::command::InitialPlan {
            lifelink: Vec::new(),
            mutations: vec![super::super::command::InitialMutation::Events(vec![
                crate::state::MagicEventKind::StackChoicesChanged {
                    object,
                    before: Box::new(before),
                    after: Box::new(after),
                },
            ])],
            mana_activations: Vec::new(),
        });
    }
    if let Some(spell) = context.spell {
        let effects = engine.plan_spell_effects(object, spell, Vec::new())?;
        let plan = engine.staged_spell_boundary(
            object,
            effects,
            super::super::resolve::StagedSpellPrelude::default(),
            true,
        )?;
        return Ok(super::super::command::initial_mutations(plan));
    }
    Ok(super::super::command::InitialPlan {
        lifelink: Vec::new(),
        mutations: vec![
            super::super::command::InitialMutation::ZoneChanges(vec![
                crate::state::ZoneChangeRequest::retire(object),
            ]),
            super::super::command::InitialMutation::Events(vec![
                super::super::resolve::stop_resolving(engine, object),
            ]),
        ],
        mana_activations: Vec::new(),
    })
}
