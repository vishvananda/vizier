//! Bind the common selection procedure to the live resolving role.

use std::borrow::Cow;

use vizier_content_magic::{AbilityDefinition, ProgramId};
use vizier_core::{ObjectId, PlayerId};

use crate::game::command::{BoundaryPlan, faulted};
use crate::game::evaluator::ProgramEffect;
use crate::game::in_flight::InFlightSubject;
use crate::game::resolve::StagedSpellPrelude;
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    EvaluatedProposal, MagicEventKind, ObjectReference, ObjectRole, SpellState, StackAbilityState,
    StackChoices,
};

#[derive(Clone, Copy)]
pub(in crate::game) enum Subject<'a> {
    Spell(&'a SpellState),
    Ability(&'a StackAbilityState),
}

impl<'a> Subject<'a> {
    /// The resolving object with the ability as which it resolves: a spell of
    /// a casting branch has the choice of its chosen form.
    pub(super) fn load(
        engine: &'a MagicEngine,
        object: ObjectId,
    ) -> Option<(Self, Cow<'a, AbilityDefinition>)> {
        match &engine.rules_query().object(object)?.role {
            // A form of a casting branch states its own choice.
            ObjectRole::Spell(spell) => Some((
                Self::Spell(spell),
                engine.rules_query().resolving_spell_ability(object)?,
            )),
            ObjectRole::StackAbility(ability) => Some((
                Self::Ability(ability),
                Cow::Borrowed(engine.pack.catalog().ability(ability.definition)?),
            )),
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => None,
        }
    }

    pub(super) fn controller(self) -> PlayerId {
        match self {
            Self::Spell(spell) => spell.controller,
            Self::Ability(ability) => ability.controller,
        }
    }

    pub(super) fn program(self) -> ProgramId {
        match self {
            Self::Spell(spell) => spell.program,
            Self::Ability(ability) => ability.program,
        }
    }

    pub(super) fn choices(self) -> &'a StackChoices {
        match self {
            Self::Spell(spell) => &spell.choices,
            Self::Ability(ability) => &ability.choices,
        }
    }

    pub(super) fn cursor_subject(self, object: ObjectId) -> InFlightSubject {
        match self {
            Self::Spell(_) => InFlightSubject::ResolutionSpell(object),
            Self::Ability(_) => InFlightSubject::ResolutionAbility(object),
        }
    }

    pub(super) fn source(self, object: ObjectId) -> ObjectReference {
        match self {
            Self::Spell(_) => ObjectReference::Live(object),
            Self::Ability(ability) => ability.source.clone(),
        }
    }

    pub(super) fn evaluate(
        self,
        engine: &MagicEngine,
        object: ObjectId,
        definition: &AbilityDefinition,
        choices: &StackChoices,
    ) -> Result<Vec<ProgramEffect>, EngineFault> {
        match self {
            Self::Spell(spell) => {
                let mut bound = spell.clone();
                bound.choices = choices.clone();
                crate::game::resolution_staged_spell::evaluate_program(
                    engine.rules_query(),
                    object,
                    &bound,
                    definition,
                    spell.program,
                )
            }
            Self::Ability(ability) => crate::game::triggers::stack_effects(
                engine.rules_query(),
                ability,
                definition,
                true,
                None,
                choices,
            ),
        }
    }

    pub(super) fn plan_prefix(
        self,
        engine: &MagicEngine,
        object: ObjectId,
        choices: StackChoices,
        effects: Vec<ProgramEffect>,
        searched: Option<MagicEventKind>,
    ) -> Result<BoundaryPlan, EngineFault> {
        let change = MagicEventKind::StackChoicesChanged {
            object,
            before: Box::new(self.choices().clone()),
            after: Box::new(choices.clone()),
        };
        match self {
            Self::Spell(spell) => {
                let mut bound = spell.clone();
                bound.choices = choices;
                let plan = engine.plan_spell_effects(object, &bound, effects)?;
                engine.staged_spell_boundary(
                    object,
                    plan,
                    StagedSpellPrelude {
                        mutations: std::iter::once(change).chain(searched).collect(),
                        ..StagedSpellPrelude::default()
                    },
                    false,
                )
            }
            Self::Ability(ability) => {
                let mut plan = crate::game::triggers::plan_evaluated_chunk(
                    engine,
                    &ObjectReference::Live(object),
                    ability,
                    effects,
                    false,
                )?;
                plan.before.push(change);
                plan.after.extend(searched);
                Ok(plan)
            }
        }
    }

    pub(super) fn finish(
        self,
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        object: ObjectId,
        choices: StackChoices,
        effects: Vec<ProgramEffect>,
        searched: Option<MagicEventKind>,
    ) -> MagicOutcome {
        match self {
            Self::Spell(spell) => {
                let mut bound = spell.clone();
                bound.choices = choices;
                let moves = effects.iter().any(|effect| {
                    matches!(
                        effect,
                        ProgramEffect::Proposal(EvaluatedProposal::ZoneMoveBatch { .. })
                    )
                });
                if moves || searched.is_some() {
                    return engine.resolve_staged_program_spell(
                        meta,
                        object,
                        &bound,
                        effects,
                        StagedSpellPrelude {
                            mutations: searched.into_iter().collect(),
                            ..StagedSpellPrelude::default()
                        },
                    );
                }
                engine.resolve_program_spell(meta, object, &bound, effects)
            }
            Self::Ability(ability) => {
                let reference = ObjectReference::Live(object);
                let mut plan = match crate::game::triggers::plan_evaluated_chunk(
                    engine, &reference, ability, effects, true,
                ) {
                    Ok(plan) => plan,
                    Err(error) => return faulted(error),
                };
                plan.after.extend(searched);
                engine.commit_with_state_based_plan(
                    meta,
                    crate::state::RulesSource::Object(reference),
                    plan,
                    engine.priority_starter(),
                )
            }
        }
    }
}
