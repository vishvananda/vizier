use super::super::evaluator::ProgramEffect;
use super::super::{EngineFault, query::RulesQuery};
use crate::state::EvaluatedProposal;
use crate::state::{DamageRecipient, MagicEventKind, RulesSource, StackAbilityState};

pub(super) struct Outputs<'a> {
    pub(super) mutations: &'a mut Vec<MagicEventKind>,
    pub(super) recipients: &'a mut Vec<DamageRecipient>,
    pub(super) draws: &'a mut Vec<super::super::draw::DrawInstruction>,
}

pub(super) fn plan<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
    effect: &ProgramEffect,
    outputs: &mut Outputs<'_>,
) -> Result<bool, EngineFault> {
    let engine = engine.into();
    if super::super::source_counter::plan_effect(engine, effect, outputs.mutations)? {
        return Ok(true);
    }
    match effect {
        ProgramEffect::Damage { target, amount }
        | ProgramEffect::Proposal(EvaluatedProposal::Damage { target, amount }) => {
            super::super::trigger_effect::push_damage(engine, outputs.recipients, target, *amount)?;
        }
        ProgramEffect::Proposal(EvaluatedProposal::DamageBatch { recipients }) => {
            for (target, amount) in recipients {
                super::super::trigger_effect::push_damage(
                    engine,
                    outputs.recipients,
                    target,
                    *amount,
                )?;
            }
        }
        ProgramEffect::RoomDoorChange {
            target,
            selection,
            unlock,
            player,
        } => {
            outputs.mutations.extend(super::super::room::mutations(
                engine, target, *selection, *unlock, *player,
            ));
        }
        ProgramEffect::AdvanceClassLevel { target, level } => {
            outputs
                .mutations
                .extend(super::super::class_level::mutation(engine, target, *level));
        }
        ProgramEffect::SetStoredInteger {
            target,
            slot,
            value,
        } => outputs
            .mutations
            .extend(super::super::stored_integer::effect_mutation(
                engine,
                target,
                *slot,
                *value,
                RulesSource::Object(ability.source.clone()),
            )?),
        ProgramEffect::GainLifeFromResolvedDamageBoundedByRecipient { player, result } => {
            let bound = match ability.source {
                crate::state::ObjectReference::Live(object) => {
                    super::super::damage_result_life_gain::variable_mana_life_gain_bound(
                        engine, object,
                    )?
                }
                // A departed source has no payment left to count.
                crate::state::ObjectReference::LastKnown(_) => i64::MAX,
            };
            let amount =
                super::super::damage_result_life_gain::resolved_life_gain(result).min(bound);
            super::super::trigger_effect::push_life_change(
                engine,
                outputs.mutations,
                *player,
                amount,
            )?;
        }
        ProgramEffect::LifeChange { player, amount } => {
            super::super::trigger_effect::push_life_change(
                engine,
                outputs.mutations,
                *player,
                *amount,
            )?;
        }
        ProgramEffect::ExchangeLifeTotals {
            players,
            maximum_difference,
        } => {
            let events = super::super::trigger_life::exchange_after(
                engine,
                outputs.mutations.iter(),
                *players,
                *maximum_difference,
            )?;
            outputs.mutations.extend(events.into_iter().flatten());
        }
        ProgramEffect::Proposal(EvaluatedProposal::Draw { player, count }) => {
            outputs.draws.push(super::super::draw::DrawInstruction {
                player: *player,
                count: *count,
                observation: None,
            });
        }
        ProgramEffect::DrawRevealDiscardUnlessCardTypes {
            player,
            allowed_type_mask,
        } => outputs.draws.push(super::super::draw::DrawInstruction {
            player: *player,
            count: 1,
            observation: Some(
                super::super::draw::DrawObservation::RevealAndDiscardUnlessCardTypes {
                    allowed_type_mask: *allowed_type_mask,
                    discard_nonmatching: true,
                },
            ),
        }),
        _ => return Ok(false),
    }
    Ok(true)
}
