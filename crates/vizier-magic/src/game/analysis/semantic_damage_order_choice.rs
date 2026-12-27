//! Damage-prevention choices rebound through visible rows.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    AnalysisHandle, SemanticObjectReference, SemanticReferenceTarget, SemanticSelectedManaSource,
    SimulationError,
};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::mana_damage::BoundaryDamageResume;
use crate::game::prevention::DamageResolution;
use crate::game::query::RulesQuery;
use crate::game::triggers::each_player_damage_payment;
use crate::game::{DamageInterceptionOption, any_player_sacrifice_damage};
use crate::state::{DamageEvent, DamageInterception, DamageRecipient, ObjectReference};
use crate::{
    CombatDamageTarget, CommandOrigin, DamageAffected, DamageInterceptionKind, MagicCommand,
    MagicEngine,
};
use vizier_core::ObjectId;
use vizier_core::PlayerId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticDamageOrderOption {
    pub id: u32,
    pub kind: DamageInterceptionKind,
    pub source: Option<AnalysisHandle>,
    pub basis: Option<crate::DamageInterceptionBasis>,
    pub share: Option<SemanticDamageShare>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticDamageShare {
    pub dealer: Option<AnalysisHandle>,
    pub recipient: SemanticReferenceTarget,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingDamageOrder {
    pub subject: SemanticDamageOrderSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub affected: SemanticReferenceTarget,
    pub incoming_spell_damage: Option<i64>,
    pub prior_answers: Vec<u32>,
    pub options: Vec<SemanticDamageOrderOption>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticDamageOrderSubject {
    Spell(AnalysisHandle),
    Ability(AnalysisHandle),
    AbilityPayment {
        ability: AnalysisHandle,
        payer: PlayerId,
        prior: Vec<SemanticDamageOrderOption>,
    },
    CombatStep,
    CombatAssignment(Vec<SemanticCombatDamageChoice>),
    ManaActivation(SemanticSelectedManaSource),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticCombatDamageChoice {
    pub source: AnalysisHandle,
    pub recipient: SemanticReferenceTarget,
    pub amount: i64,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingDamageOrder>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::DamageOrder {
        proposal,
        choices,
        affected,
        options,
        ..
    } = &cursor.stage
    else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || (cursor.evaluation.is_some()
            && !matches!(cursor.subject, InFlightSubject::ResolutionAbility(_)))
        || (cursor.boundary_damage.is_some() && cursor.subject != InFlightSubject::TurnBoundary)
        || choices.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || options.is_empty()
        || options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let subject = match cursor.subject {
        InFlightSubject::ResolutionSpell(spell) => {
            SemanticDamageOrderSubject::Spell(context.bound_object(spell)?)
        }
        InFlightSubject::ResolutionAbility(object) if let Some(evaluation) = &cursor.evaluation => {
            let Ok((rebuilt, rebuilt_evaluation)) =
                crate::game::resolution_evaluation::rebuild_first_spell_damage(
                    engine, object, choices,
                )
            else {
                return Ok(None);
            };
            if rebuilt_evaluation != *evaluation
                || rebuilt.proposal != *proposal
                || rebuilt.affected != *affected
                || rebuilt.player != cursor.decision_player
                || rebuilt.options != *options
            {
                return Ok(None);
            }
            SemanticDamageOrderSubject::Spell(context.bound_object(object)?)
        }
        InFlightSubject::ResolutionAbility(object) => {
            payment_subject(engine, context, object, proposal, choices)?.unwrap_or(
                SemanticDamageOrderSubject::Ability(context.bound_object(object)?),
            )
        }
        InFlightSubject::TurnBoundary => {
            let Some(activation) = mana_activation(engine, context, cursor)? else {
                return Ok(None);
            };
            SemanticDamageOrderSubject::ManaActivation(activation)
        }
        InFlightSubject::CombatDamage => SemanticDamageOrderSubject::CombatStep,
        InFlightSubject::CombatDamageAssignment => {
            let Some(stored) = engine
                .idempotency
                .get(&(cursor.meta.actor, cursor.meta.command_id))
            else {
                return Ok(None);
            };
            let MagicCommand::AssignCombatDamage { assignments } = &stored.command else {
                return Ok(None);
            };
            if stored.meta != cursor.meta
                || assignments.is_empty()
                || assignments.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            {
                return Ok(None);
            }
            SemanticDamageOrderSubject::CombatAssignment(
                assignments
                    .iter()
                    .map(|assignment| {
                        Ok(SemanticCombatDamageChoice {
                            source: context.bound_object(assignment.source)?,
                            recipient: match assignment.recipient {
                                CombatDamageTarget::Player(player) => {
                                    SemanticReferenceTarget::Player(player)
                                }
                                CombatDamageTarget::Object(object) => {
                                    SemanticReferenceTarget::Object(
                                        SemanticObjectReference::Present(
                                            context.bound_object(object)?,
                                        ),
                                    )
                                }
                            },
                            amount: assignment.amount,
                        })
                    })
                    .collect::<Result<_, SimulationError>>()?,
            )
        }
        InFlightSubject::ReturnEntry(_)
        | InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    };
    let affected = match affected {
        DamageAffected::Player(player) => SemanticReferenceTarget::Player(*player),
        DamageAffected::Object(object) => SemanticReferenceTarget::Object(
            SemanticObjectReference::Present(context.bound_object(*object)?),
        ),
    };
    let options = options
        .iter()
        .map(|option| bound_option(context, option))
        .collect::<Result<Vec<_>, SimulationError>>()?;
    let prior_answers = match &subject {
        SemanticDamageOrderSubject::AbilityPayment { .. } => Vec::new(),
        SemanticDamageOrderSubject::ManaActivation(_) => {
            let Some(answers) = mana_answers(engine, context.view.viewer, cursor)? else {
                return Ok(None);
            };
            answers
        }
        SemanticDamageOrderSubject::Spell(_)
        | SemanticDamageOrderSubject::Ability(_)
        | SemanticDamageOrderSubject::CombatStep
        | SemanticDamageOrderSubject::CombatAssignment(_) => {
            let query = engine.rules_query();
            let Some(answers) =
                prior_answers(engine, &query, context.view.viewer, proposal, choices)
                    .map_err(|_| SimulationError::InvalidObservation)?
            else {
                return Ok(None);
            };
            answers
        }
    };
    Ok(Some(SemanticPendingDamageOrder {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        affected,
        incoming_spell_damage: incoming_spell_damage(engine),
        prior_answers,
        options,
    }))
}

fn mana_activation(
    engine: &MagicEngine,
    context: &Context,
    cursor: &InFlightAction,
) -> Result<Option<SemanticSelectedManaSource>, SimulationError> {
    let Some(progress) = cursor.boundary_damage.as_ref() else {
        return Ok(None);
    };
    let Some(stored) = engine
        .idempotency
        .get(&(cursor.meta.actor, cursor.meta.command_id))
    else {
        return Ok(None);
    };
    let MagicCommand::ActivateManaAbility { activation } = stored.command else {
        return Ok(None);
    };
    if stored.meta != cursor.meta
        || progress.resume != BoundaryDamageResume::Command
        || progress.player != cursor.meta.player
        || progress.activations.as_slice() != [activation]
    {
        return Ok(None);
    }
    Ok(Some(SemanticSelectedManaSource {
        source: context.bound_object(activation.source)?,
        ability_ordinal: activation.ability_ordinal,
        mana_kind: activation.mana_kind,
        sacrifice: activation
            .sacrifice
            .map(|object| context.bound_object(object))
            .transpose()?,
        counters_removed: activation.counters_removed,
    }))
}

fn mana_answers(
    engine: &MagicEngine,
    viewer: PlayerId,
    cursor: &InFlightAction,
) -> Result<Option<Vec<u32>>, SimulationError> {
    let Some(progress) = cursor.boundary_damage.as_ref() else {
        return Ok(None);
    };
    let [activation] = progress.activations.as_slice() else {
        return Ok(None);
    };
    let count = progress
        .selections
        .iter()
        .fold(0_usize, |count, selection| {
            count.saturating_add(selection.choices.len())
        });
    if count > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Ok(None);
    }
    if count == 0 {
        return Ok(Some(Vec::new()));
    }
    let mut answers = Some(Vec::with_capacity(count));
    let replay = engine
        .direct_mana_damage_history(cursor.meta, *activation, |query, selection| {
            if let Some(visible) = &mut answers {
                match prior_answers(
                    engine,
                    query,
                    viewer,
                    &selection.proposal,
                    &selection.choices,
                )? {
                    Some(previous) => visible.extend(previous),
                    None => answers = None,
                }
            }
            Ok(())
        })
        .map_err(|_| SimulationError::InvalidObservation)?;
    Ok(answers.filter(|answers| answers.len() == count && replay == *progress))
}

pub(in crate::game::analysis) fn incoming_spell_damage(engine: &MagicEngine) -> Option<i64> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightSubject::ResolutionSpell(spell) = cursor.subject else {
        return None;
    };
    let InFlightStage::DamageOrder {
        proposal,
        affected: DamageAffected::Object(object),
        options,
        ..
    } = &cursor.stage
    else {
        return None;
    };
    let [first, second] = options.as_slice() else {
        return None;
    };
    if cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !matches!(
            (first.kind, second.kind),
            (
                DamageInterceptionKind::Redirection,
                DamageInterceptionKind::Decline
            ) | (
                DamageInterceptionKind::Decline,
                DamageInterceptionKind::Redirection
            )
        )
    {
        return None;
    }
    let DamageResolution::Choice(current) =
        engine.damage_after_prevention(proposal.clone()).ok()?
    else {
        return None;
    };
    if current.affected != DamageAffected::Object(*object) || current.options != *options {
        return None;
    }
    let mut packets = current
        .progress
        .damage
        .assignments
        .iter()
        .flat_map(|assignment| {
            assignment
                .recipients
                .iter()
                .filter_map(|recipient| match recipient {
                    DamageRecipient::Object {
                        object: target,
                        amount,
                    } if *target == *object => Some((&assignment.source, amount.get())),
                    DamageRecipient::Object { .. } | DamageRecipient::Player { .. } => None,
                })
        });
    let (source, amount) = packets.next()?;
    (packets.next().is_none() && *source == ObjectReference::Live(spell) && amount > 0)
        .then_some(amount)
}

fn prior_answers(
    engine: &MagicEngine,
    query: &RulesQuery<'_>,
    viewer: PlayerId,
    proposal: &DamageEvent,
    choices: &[DamageInterception],
) -> Result<Option<Vec<u32>>, crate::EngineFault> {
    let mut progress = None;
    let mut answers = Vec::with_capacity(choices.len());
    for (index, selected) in choices.iter().enumerate() {
        let current = query.damage_with_progress(proposal.clone(), &choices[..index], progress)?;
        let DamageResolution::Choice(previous) = current else {
            return Ok(None);
        };
        if engine.decision_authority(previous.player) != Some(viewer) {
            return Ok(None);
        }
        let Some(option) = previous
            .options
            .iter()
            .find(|option| option.interception == *selected)
        else {
            return Ok(None);
        };
        answers.push(option.id);
        progress = Some(*previous.progress);
    }
    Ok(Some(answers))
}

fn bound_option(
    context: &Context,
    option: &DamageInterceptionOption,
) -> Result<SemanticDamageOrderOption, SimulationError> {
    Ok(SemanticDamageOrderOption {
        id: option.id,
        kind: option.kind,
        basis: Some(option.basis()),
        share: option
            .share()
            .map(|share| bound_share(context, share))
            .transpose()?,
        source: option
            .source
            .map(|source| context.bound_object(source))
            .transpose()?,
    })
}

fn bound_share(
    context: &Context,
    share: crate::game::DamageOrderShare,
) -> Result<SemanticDamageShare, SimulationError> {
    Ok(SemanticDamageShare {
        dealer: share
            .dealer
            .map(|dealer| context.bound_object(dealer))
            .transpose()?,
        recipient: match share.recipient {
            DamageAffected::Player(player) => SemanticReferenceTarget::Player(player),
            DamageAffected::Object(object) => SemanticReferenceTarget::Object(
                SemanticObjectReference::Present(context.bound_object(object)?),
            ),
        },
        amount: share.amount,
    })
}

fn payment_subject(
    engine: &MagicEngine,
    context: &Context,
    object: ObjectId,
    proposal: &DamageEvent,
    history: &[DamageInterception],
) -> Result<Option<SemanticDamageOrderSubject>, SimulationError> {
    let raw = each_player_damage_payment::damage_proposal(engine, object)
        .map_err(|_| SimulationError::InvalidObservation)?;
    let (payer, raw) = if let Some(raw) = raw {
        let Some(payer) = each_player_damage_payment::damage_anchor(&raw) else {
            return Ok(None);
        };
        (payer, raw)
    } else {
        let batch_answers = engine.in_flight.as_ref().map_or(&[][..], |cursor| {
            cursor.batch_optional_payment_answers.as_slice()
        });
        if let Some(payer) = crate::game::batch_optional_payments::damage_anchor(batch_answers) {
            let raw = crate::game::batch_optional_payments::resume_damage_proposal(
                engine,
                object,
                payer,
                batch_answers,
            )
            .map_err(|_| SimulationError::InvalidObservation)?;
            (payer, raw)
        } else {
            let Some(payer) = any_player_sacrifice_damage::original_damage_payer(proposal) else {
                return Ok(None);
            };
            let Some(raw) =
                any_player_sacrifice_damage::payment_damage_proposal(engine, object, payer)
                    .map_err(|_| SimulationError::InvalidObservation)?
            else {
                return Ok(None);
            };
            (payer, raw)
        }
    };
    if history.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Ok(None);
    }
    let query = engine.rules_query();
    let mut prior = Vec::with_capacity(history.len());
    let mut current = query
        .damage_after_prevention(raw.clone(), &[])
        .map_err(|_| SimulationError::InvalidObservation)?;
    for (index, answer) in history.iter().enumerate() {
        let DamageResolution::Choice(choice) = current else {
            return Ok(None);
        };
        let Some(option) = choice
            .options
            .iter()
            .find(|option| option.interception == *answer)
        else {
            return Ok(None);
        };
        prior.push(bound_option(context, option)?);
        current = query
            .damage_with_progress(raw.clone(), &history[..=index], Some(*choice.progress))
            .map_err(|_| SimulationError::InvalidObservation)?;
    }
    let DamageResolution::Choice(choice) = current else {
        return Ok(None);
    };
    if choice.proposal != *proposal || choice.choices != history {
        return Ok(None);
    }
    Ok(Some(SemanticDamageOrderSubject::AbilityPayment {
        ability: context.bound_object(object)?,
        payer,
        prior,
    }))
}
