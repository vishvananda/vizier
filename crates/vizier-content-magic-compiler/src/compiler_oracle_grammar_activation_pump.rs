//! Fixed-duration pumps and their ordered riders.

use oracle_ir_grammar::model::ir::{
    self, Change, EffectSubjects,
    Expr::{self, Constant},
    Instruction, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
};

use crate::compiler_activated::{self_characteristics, threshold};
use crate::{ActivationSourceDisposition, ActivationSpec};

use super::{
    Lowered, Source, activation, aura, delayed_events, first_target, single_announced_target,
    single_operation, spell_program, unannounced, unrestricted_activation,
};

#[path = "compiler_oracle_grammar_aura_pumps.rs"]
mod aura_pumps;
#[path = "compiler_oracle_grammar_continuous_riders.rs"]
mod riders;

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: Option<aura::Host>,
    source: Source<'_>,
) -> Option<Lowered> {
    if let Some(lowered) = riders::lower(cost, limits, announcement, body, source.clause) {
        return Some(lowered);
    }
    if let Some(lowered) =
        host.and_then(|host| aura_pumps::lower(cost, limits, announcement, body, host))
    {
        return Some(lowered);
    }
    if let Some(lowered) = shroud_and_skip_untap(cost, limits, announcement, body, source) {
        return Some(lowered);
    }
    let [Instruction::Effect { operation, .. }, followup] = body.instructions.as_slice() else {
        return None;
    };
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let activation = activation::fixed_activation(cost, limits)?;
    if !unannounced(announcement)
        || activation.taps_source
        || activation.source_disposition != ActivationSourceDisposition::None
        || activation.mana_cost.is_none()
    {
        return None;
    }
    if let [Change::GrantKeyword(keyword)] = changes.as_slice()
        && let Instruction::Effect { operation, .. } = followup
        && let Some(amount) = controller_damage(operation)
    {
        return Some(self_characteristics::keyword_and_controller_damage(
            activation,
            super::super::keywords::granted_flag(keyword)?,
            amount,
        ));
    }
    let [
        Change::Pump {
            power: Constant(power),
            toughness: Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let stats = [*power, *toughness];
    match followup {
        Instruction::Effect { operation, .. } if ignore_defender(operation) => Some(
            self_characteristics::pump_and_ignore_defender(activation, stats),
        ),
        Instruction::Effect { operation, .. } => {
            Some(self_characteristics::pump_and_controller_damage(
                activation,
                stats,
                controller_damage(operation)?,
            ))
        }
        Instruction::If { .. } if unrestricted_activation(limits) => {
            let (ast, _, _) =
                activation::ordinary_effect(activation, None, announcement, operation, None)?;
            threshold::append_delayed_source_sacrifice(ast, sacrifice_threshold(followup)?)
        }
        _ => None,
    }
}

fn controller_damage(operation: &Operation) -> Option<i64> {
    let Operation::DealDamage {
        source: ObjectRef::Source,
        recipients: ir::Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
        amount: Constant(amount),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = operation
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    (*amount > 0).then_some(*amount)
}

fn shroud_and_skip_untap(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{EffectEvaluation, RuleChange, UntapBehavior};
    let [
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
                    changes: keywords,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
                    changes: untap,
                    duration: ir::Duration::DuringNextUntapStep(PlayerRef::AbilityController),
                    evaluation: EffectEvaluation::LiveObjects,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::SetTapped {
                    objects: ObjectSet::One(ObjectRef::Source),
                    tapped: true,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !unannounced(announcement)
        || !unrestricted_activation(limits)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(_)])
        || !matches!(
            keywords.as_slice(),
            [Change::GrantKeyword(ir::Keyword::Shroud)]
        )
        || !matches!(
            untap.as_slice(),
            [Change::Rule(RuleChange::UntapStep {
                behavior: UntapBehavior::Skip,
                players: PlayerSet::One(PlayerRef::AbilityController),
            })]
        )
    {
        return None;
    }
    let explicit_source = source
        .clause
        .is_some_and(|clause| clause.ends_with(" Tap this creature."));
    Some(crate::compiler_activated::effects::source_shroud_untap(
        activation::fixed_activation(cost, limits)?,
        explicit_source,
    ))
}

fn ignore_defender(operation: &Operation) -> bool {
    matches!(operation, Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } if matches!(changes.as_slice(), [Change::Rule(ir::RuleChange::AttackException {
        ignore: ir::AttackCheck::Defender,
        defenders: ir::AttackDefenders::Any,
    })]))
}

fn sacrifice_threshold(followup: &Instruction) -> Option<u32> {
    let Instruction::If {
        condition:
            ir::Condition::Compare {
                left: ir::Expr::TimesActivatedThisTurn,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::GreaterOrEqual,
                        value: Constant(threshold),
                    },
            },
        then,
        otherwise,
    } = followup
    else {
        return None;
    };
    if !otherwise.instructions.is_empty()
        || !matches!(
            single_operation(delayed_events::next_end_step(single_operation(then)?)?),
            Some(Operation::Sacrifice {
                objects: ObjectSet::One(ObjectRef::Source),
                players: PlayerSet::One(PlayerRef::AbilityController),
                choose: None,
            })
        )
    {
        return None;
    }
    u32::try_from(*threshold)
        .ok()
        .filter(|threshold| *threshold > 0)
}

pub(super) fn creature_count_pump(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    operation: &Operation,
) -> Option<Lowered> {
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [ir::Change::Pump { power, toughness }] = changes.as_slice() else {
        return None;
    };
    if activation.source_disposition.leaves_battlefield()
        || !first_target(objects)
        || ![power, toughness].iter().all(|amount| {
            matches!(amount,
        Expr::CountObjects(objects) if matches!(objects.as_ref(), ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter,
        } if activation::controlled_creatures(filter)))
        })
    {
        return None;
    }
    Some(crate::compiler_activated::creature_count_pump::count_pump(
        activation,
        spell_program::creature_filter(single_announced_target(announcement)?)?,
    ))
}
