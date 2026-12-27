//! Collect all controller answers before applying a simultaneous state-based batch.
//! Retain legend survivors and individually bound destruction effects in APNAP order.

use super::damage_death_replacement::{DeathAnswer, DeathChoice};
use super::destruction_protection;
use super::in_flight::{
    InFlightStage, ObjectGroupChoiceSpec, PlayerChoicePurpose, RuleReplacementProposal,
    RuleReplacementSelection,
};
use super::query_environment::RulesEnvironment;
use super::state_based::ActionError;
use super::triggers::ObservedTrigger;
use super::umbra_armor::Protection;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{MagicEventKind, MagicState};
use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone)]
pub(super) struct Choice {
    pub controller: PlayerId,
    pub anchor: ObjectId,
    pub action: Action,
}

#[derive(Debug, Clone)]
pub(super) enum Action {
    Object(Vec<ObjectId>),
    /// The players who can protect a Siege that has no protector.
    Protector(Vec<PlayerId>),
    Protection {
        proposal: RuleReplacementProposal,
        options: Vec<crate::PendingReplacementOption>,
    },
    CommanderReturn(ObjectGroupChoiceSpec),
    /// The host of a permanent that owes its choice as it turned face up.
    FaceUpHost(ObjectGroupChoiceSpec),
    /// A card that returns from temporary exile asks as it enters. The entry
    /// questions own the stage.
    ReturnEntry,
    Death {
        choice: DeathChoice,
        prior_objects: Vec<ObjectId>,
    },
}

impl Choice {
    pub(super) fn stage(&self) -> Result<InFlightStage, EngineFault> {
        Ok(match &self.action {
            Action::Object(candidates) => InFlightStage::ObjectChoice {
                candidates: candidates.clone(),
                chosen: Vec::new(),
            },
            // The turn boundary has no other choice of a player.
            Action::Protector(candidates) => InFlightStage::PlayerChoice {
                candidates: candidates.clone(),
                purpose: PlayerChoicePurpose::ResolutionOpponent,
            },
            Action::Protection { proposal, options } => InFlightStage::ReplacementChoice {
                proposal: proposal.clone(),
                options: options.clone(),
            },
            Action::CommanderReturn(choice) | Action::FaceUpHost(choice) => {
                super::commander_return::stage(choice.clone())
            }
            Action::ReturnEntry => return Err(EngineFault::InvalidInFlightCursor),
            Action::Death {
                choice,
                prior_objects,
            } => InFlightStage::ReplacementChoice {
                proposal: RuleReplacementProposal::DeathZoneMove {
                    target: choice.target,
                    player: choice.controller,
                    prior_objects: prior_objects.clone(),
                },
                options: super::state_based_death_choice::options(choice)?,
            },
        })
    }
}

pub(super) enum Derived {
    Pending(Choice),
    Complete(Vec<MagicEventKind>),
}

pub(super) fn derive(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
    answers: &[ObjectId],
    waiting: &[ObservedTrigger],
) -> Result<Derived, EngineFault> {
    derive_with_deaths(state, queries, checked, answers, &[], waiting)
}

pub(super) fn derive_with_deaths(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
    object_answers: &[ObjectId],
    death_answers: &[DeathAnswer],
    waiting: &[ObservedTrigger],
) -> Result<Derived, EngineFault> {
    derive_with_protections(
        state,
        queries,
        checked,
        SbaSelections {
            objects: object_answers,
            protections: &[],
            deaths: death_answers,
        },
        waiting,
        false,
    )
}

#[derive(Clone, Copy)]
pub(super) struct SbaSelections<'a> {
    pub objects: &'a [ObjectId],
    pub protections: &'a [RuleReplacementSelection],
    pub deaths: &'a [DeathAnswer],
}

pub(super) fn derive_with_protections(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    checked: bool,
    answers: SbaSelections<'_>,
    waiting: &[ObservedTrigger],
    find_earlier_protection: bool,
) -> Result<Derived, EngineFault> {
    // The protector is chosen before the rest of the batch, which reads it.
    if queries.pack.damageable_types()[2].is_some()
        && let Some(choice) = super::battle::protector_choice(state, queries.query(state))
    {
        return Ok(Derived::Pending(Choice {
            controller: choice.controller,
            anchor: choice.battle,
            action: Action::Protector(choice.candidates),
        }));
    }
    let mut legends = if queries.pack.has_legendary() {
        super::legend_rule::decisions::Decisions::derive(
            state,
            queries.pack,
            queries.rules,
            checked,
            &[],
        )?
    } else {
        super::legend_rule::decisions::Decisions::empty()
    };
    let query = queries.query(state);
    let order = query.players_in_apnap_order_iter();
    let rank = |player| order.clone().position(|value| value == player);
    let mut object_index = 0;
    let mut protection_answers = answers.protections.iter();
    let mut replacements = Vec::new();
    loop {
        let legend = legends.pending().map(|group| Choice {
            controller: group.controller,
            anchor: group.anchor(),
            action: Action::Object(legends.candidates()),
        });
        let victims = legends.chosen_victims()?.into_iter().collect();
        let deferred = legends.deferred_objects();
        let (mutations, destruction) = match super::state_based::mutations_with_choices(
            state,
            queries,
            checked,
            &victims,
            (
                &replacements,
                legend.is_none().then_some(answers.deaths),
                true,
            ),
            &deferred,
            waiting,
        ) {
            Ok(mutations) => (mutations, None),
            Err(ActionError::Fault(fault)) => return Err(fault),
            Err(ActionError::Death(choice)) => {
                if object_index != answers.objects.len() || protection_answers.next().is_some() {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                return Ok(Derived::Pending(Choice {
                    controller: choice.controller,
                    anchor: choice.target,
                    action: Action::Death {
                        choice,
                        prior_objects: answers.objects.to_vec(),
                    },
                }));
            }
            Err(ActionError::Destruction { target, options }) => {
                let controller = query
                    .current_controller(target)
                    .map_err(|_| EngineFault::Characteristics)?
                    .ok_or(EngineFault::CreatureOwner)?;
                let action = if destruction_protection::needs_effect_identity(&options) {
                    Action::Protection {
                        proposal: RuleReplacementProposal::Destruction {
                            target,
                            player: query
                                .surviving_rule_chooser(controller)
                                .ok_or(EngineFault::DecisionRouting)?,
                            prior_objects: answers.objects[..object_index].to_vec(),
                        },
                        options: destruction_protection::options(query, target, &options)?,
                    }
                } else {
                    let candidates = options
                        .iter()
                        .map(|option| match option {
                            Protection::Aura(source)
                            | Protection::AuraIndestructible { aura: source, .. } => Ok(*source),
                            Protection::Regeneration(_) | Protection::StaticRegeneration(_) => {
                                Ok(target)
                            }
                            Protection::DamageRemoval(_)
                            | Protection::ShieldCounter
                            | Protection::CounterRemoval(_) => {
                                Err(EngineFault::InvalidInFlightChoices)
                            }
                        })
                        .collect::<Result<_, _>>()?;
                    Action::Object(candidates)
                };
                (
                    Vec::new(),
                    Some((
                        Choice {
                            controller,
                            anchor: target,
                            action,
                        },
                        options,
                    )),
                )
            }
        };
        let choose_legend = legend.as_ref().is_some_and(|legend| {
            destruction
                .as_ref()
                .is_none_or(|(other, _)| rank(legend.controller) <= rank(other.controller))
        });
        let pending = if choose_legend {
            legend
        } else {
            destruction.as_ref().map(|(choice, _)| choice.clone())
        };
        let Some(pending) = pending else {
            // All groups are decided; the complete batch includes their victims.
            legends.victims()?;
            if object_index != answers.objects.len() || protection_answers.next().is_some() {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            return Ok(Derived::Complete(mutations));
        };
        if let Action::Protection { proposal, options } = &pending.action {
            let Some(answer) = protection_answers.next() else {
                if !find_earlier_protection && object_index != answers.objects.len() {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                return Ok(Derived::Pending(pending));
            };
            let (_, protections) = destruction.ok_or(EngineFault::InvalidInFlightChoices)?;
            let replacement =
                destruction_protection::select(proposal, options, &protections, answer)?;
            replacements.push((pending.anchor, replacement));
            continue;
        }
        let Some(answer) = answers.objects.get(object_index) else {
            if protection_answers.next().is_some() {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            return Ok(Derived::Pending(pending));
        };
        object_index += 1;
        if choose_legend {
            legends.answer(*answer)?;
        } else {
            let Action::Object(candidates) = pending.action else {
                return Err(EngineFault::InvalidInFlightChoices);
            };
            let index = candidates
                .iter()
                .position(|candidate| candidate == answer)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            replacements.push((
                pending.anchor,
                destruction.expect("destruction choice").1[index],
            ));
        }
    }
}

pub(super) fn retained_answers(engine: &MagicEngine) -> &[ObjectId] {
    use super::in_flight::{InFlightStage, InFlightSubject};
    match engine.in_flight.as_ref() {
        Some(cursor) if cursor.subject == InFlightSubject::TurnBoundary => match &cursor.stage {
            InFlightStage::ObjectChoice { chosen, .. } => chosen,
            _ => &[],
        },
        _ => &[],
    }
}

pub(super) fn choice_after(
    engine: &MagicEngine,
    answers: &[ObjectId],
) -> Option<(ObjectId, PlayerId, Vec<ObjectId>)> {
    let protections = engine
        .in_flight
        .as_ref()
        .filter(|cursor| {
            cursor.subject == super::in_flight::InFlightSubject::TurnBoundary
                && matches!(cursor.stage, InFlightStage::ObjectChoice { .. })
        })
        .map_or(&[][..], |cursor| {
            cursor.rule_replacement_selections.as_slice()
        });
    choice_after_with_protections(engine, answers, protections)
}

pub(super) fn choice_after_with_protections(
    engine: &MagicEngine,
    answers: &[ObjectId],
    protections: &[RuleReplacementSelection],
) -> Option<(ObjectId, PlayerId, Vec<ObjectId>)> {
    let Derived::Pending(pending) = derive_with_protections(
        &engine.state,
        engine.query_environment(),
        false,
        SbaSelections {
            objects: answers,
            protections,
            deaths: &[],
        },
        &[],
        false,
    )
    .ok()?
    else {
        return None;
    };
    let chooser = engine
        .rules_query()
        .surviving_rule_chooser(pending.controller)?;
    let Action::Object(candidates) = pending.action else {
        return None;
    };
    Some((pending.anchor, chooser, candidates))
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    answer: ObjectId,
    chosen: &[ObjectId],
    continued: &mut super::in_flight::InFlightAction,
) -> MagicOutcome {
    let result = (|| {
        let (_, _, candidates) =
            choice_after_with_protections(engine, chosen, &continued.rule_replacement_selections)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
        if !candidates.contains(&answer) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut answers = chosen.to_vec();
        answers.push(answer);
        let derived = derive_with_protections(
            &engine.state,
            engine.query_environment(),
            false,
            SbaSelections {
                objects: &answers,
                protections: &continued.rule_replacement_selections,
                deaths: &[],
            },
            &[],
            false,
        )?;
        apply_derived(
            engine,
            meta,
            continued,
            derived,
            answers,
            super::legend_rule::LEGEND_RULE,
        )
    })();
    result.unwrap_or_else(super::command::faulted)
}

pub(super) fn apply_derived(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    continued: &mut super::in_flight::InFlightAction,
    derived: Derived,
    objects: Vec<ObjectId>,
    rule: crate::state::RuleTag,
) -> Result<MagicOutcome, EngineFault> {
    let pending = match derived {
        Derived::Pending(pending) => pending,
        Derived::Complete(mutations) => {
            return Ok(engine.commit(meta, crate::state::RulesSource::Rule(rule), mutations));
        }
    };
    let chooser = engine
        .rules_query()
        .surviving_rule_chooser(pending.controller)
        .ok_or(EngineFault::DecisionRouting)?;
    match pending.stage()? {
        InFlightStage::ObjectChoice { candidates, .. } => {
            continued.continue_legend_choice(chooser, candidates, objects)?;
            engine.in_flight = Some(continued.clone());
            let pending = engine
                .pending_object_choice_decision()
                .ok_or(EngineFault::DecisionRouting)?;
            Ok(MagicOutcome::SuspendedObjectChoice(pending))
        }
        InFlightStage::PlayerChoice {
            candidates,
            purpose,
        } => {
            continued.continue_boundary_player_choice(chooser, candidates, purpose)?;
            engine.in_flight = Some(continued.clone());
            let pending = engine
                .pending_target_decision()
                .ok_or(EngineFault::DecisionRouting)?;
            Ok(MagicOutcome::Suspended(pending))
        }
        InFlightStage::ReplacementChoice { proposal, options } => {
            continued.continue_replacement_choice(chooser, proposal, options)?;
            engine.in_flight = Some(continued.clone());
            let pending = engine
                .pending_replacement_decision()
                .ok_or(EngineFault::DecisionRouting)?;
            Ok(MagicOutcome::SuspendedReplacement(pending))
        }
        _ => Err(EngineFault::DecisionRouting),
    }
}
