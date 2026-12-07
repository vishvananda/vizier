//! Spell damage interception with a bound source, payment, or prevention receipt.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageReplacementOutcome, DamageSourceSpec, EffectDuration, EffectPrimitive, EffectRecipient,
    EffectSpec, ManaCostExpr, ManaSymbol, NumberExpr, NumberVariable, PreventedDamageKind,
    PreventionPaymentSpec, ReplacementEffectSpec, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
    compiler_prevention_target::targeted_prevention,
};

use super::super::{
    Lowered, creature_permanent, creature_target, first_target, permanents, player_rules,
    single_operation, single_target, unannounced,
};
use super::{choice, damage_replacement, damage_replacement_body};
use ir::{
    DamageKind, DamageRecipients, EventChange, Expr, Instruction, ObjectFilter, ObjectKind,
    ObjectRef, Operation, PlayerRef, PlayerSet, Recipients, ReplacementLimit,
};

pub(in super::super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let [
        Instruction::Effect {
            result,
            operation: first,
        },
        Instruction::Effect {
            operation: second, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    match first {
        Operation::ChooseObjects {
            player: PlayerRef::AbilityController,
            count: ir::Count::Exactly(Expr::Constant(1)),
            objects: ir::ObjectSet::DamageSources(ObjectFilter::Any),
            constraints,
        } if constraints.is_empty() && unannounced(announcement) => chosen_source(second, result),
        Operation::CreateReplacement { .. } => {
            let (
                event,
                ReplacementLimit::TotalDamage(amount),
                EventChange::PreventDamage(ir::DamagePrevention::All),
            ) = damage_replacement(first)?
            else {
                return None;
            };
            if !matches!(event.kind, DamageKind::Any)
                || !matches!(event.sources, ObjectFilter::Any)
                || !matches!(event.source_kind, ObjectKind::Any)
            {
                return None;
            }
            match second {
                Operation::CreateContinuousEffect { .. } => {
                    paid_shield(announcement, &event.recipients, amount, second)
                }
                Operation::CreateDelayedTrigger { .. } => {
                    counter_rider(announcement, &event.recipients, amount, result, second)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn chosen_source(replacement: &Operation, choice_result: &ir::ResultId) -> Option<Lowered> {
    let (event, ReplacementLimit::NextOccurrence, body) = damage_replacement_body(replacement)?
    else {
        return None;
    };
    if !matches!(event.kind, DamageKind::Any)
        || !matches!(event.source_kind, ObjectKind::Any)
        || !controller_recipient(&event.recipients)
        || !matches!(&event.sources,
            ObjectFilter::SameObject(ObjectRef::Result { result, phase: ir::ObjectPhase::Before, index: 0 })
                if result.0 == choice_result.0)
    {
        return None;
    }
    let (effect, syntax, mechanic) = match body.instructions.as_slice() {
        [
            Instruction::Effect {
                result: prevention,
                operation:
                    Operation::ModifyEvent {
                        change: EventChange::PreventDamage(ir::DamagePrevention::All),
                    },
            },
            Instruction::Effect {
                operation:
                    Operation::GainLife {
                        amount: Expr::Performed(prevented),
                        players: PlayerSet::One(PlayerRef::AbilityController),
                    },
                ..
            },
        ] if prevention.0 == prevented.0 => (
            EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::All,
                subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
                source: DamageSourceSpec::Chosen { color: None },
                kind: PreventedDamageKind::Any,
                rider: DamagePreventionRider::GainLifeEqualToPrevented,
            }),
            "spell.chosen_source_prevention_gain_life",
            "damage.prevention.chosen_source_gain_life",
        ),
        [
            Instruction::Effect {
                operation:
                    Operation::DealDamage {
                        source: ObjectRef::Source,
                        recipients:
                            Recipients::Players(PlayerSet::One(PlayerRef::ControllerOf(source))),
                        amount: Expr::EventAmount,
                        preventable: true,
                        rider: None,
                        additional: additional_damage,
                    },
                ..
            },
        ] if additional_damage.is_empty()
            && matches!(
                source.as_ref(),
                ObjectRef::Damage(ir::DamageSubject::Source)
            ) =>
        {
            (
                choice::replacement(
                    EffectRecipient::AbilityController,
                    DamageReplacementOutcome::ReflectToSourceController,
                ),
                "spell.chosen_source_damage_reflection",
                "damage.reflection.chosen_source_controller",
            )
        }
        _ => return None,
    };
    Some((
        spell_effects(Vec::new(), vec![effect], None),
        syntax,
        mechanic,
    ))
}

fn controller_recipient(recipients: &DamageRecipients) -> bool {
    matches!(
        recipients,
        DamageRecipients::Players(PlayerSet::One(PlayerRef::AbilityController))
    )
}

pub(super) fn creature_redirection(
    announcement: &ir::Announcement,
    operation: &Operation,
) -> Option<Lowered> {
    let (event, ReplacementLimit::UntilExpired, body) = damage_replacement_body(operation)? else {
        return None;
    };
    if !unannounced(announcement)
        || !matches!(event.kind, DamageKind::Any)
        || !matches!(event.sources, ObjectFilter::Any)
        || !matches!(event.source_kind, ObjectKind::Any)
        || !matches!(
            event.recipients,
            DamageRecipients::Objects(ObjectFilter::CardType(CardType::Creature))
        )
    {
        return None;
    }
    let [
        Instruction::Optional {
            decider: PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        single_operation(body)?,
        Operation::ModifyEvent {
            change: EventChange::RedirectDamage {
                recipients: Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
                amount: ir::DamageRedirectAmount::All
            },
        }
    ) {
        return None;
    }
    Some((
        spell_effects(
            Vec::new(),
            vec![EffectSpec::ReplacementEffect(
                ReplacementEffectSpec::CreatureDamageToController,
            )],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.creature_damage_redirection_to_controller",
        "damage.redirection.creature_to_controller",
    ))
}

fn paid_shield(
    announcement: &ir::Announcement,
    recipients: &DamageRecipients,
    amount: &Expr,
    permission: &Operation,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::DamageRecipient)
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            recipients,
            DamageRecipients::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
    {
        return None;
    }
    let Operation::CreateContinuousEffect {
        affected: ir::EffectSubjects::Players(PlayerSet::One(PlayerRef::AbilityController)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
        source: ObjectRef::Source,
    } = permission
    else {
        return None;
    };
    let [
        ir::Change::PlayerRule(ir::PlayerRule::SpecialAction {
            body,
            cost: Some(cost),
            limit: None,
            during: None,
            instant_speed: true,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    let (ir::Operand::List(programs), ir::Operand::List(cost)) = (body.as_ref(), cost.as_ref())
    else {
        return None;
    };
    let ([ir::Operand::Program(program)], [cost]) = (programs.as_slice(), cost.as_slice()) else {
        return None;
    };
    let EffectSpec::Primitive(EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::Next(NumberExpr::Constant(paid_amount)),
        ..
    }) = super::next_damage_to_any_target(announcement, single_operation(program)?)?
    else {
        return None;
    };
    let mana_cost = ManaCostExpr {
        symbols: vec![ManaSymbol::Generic(player_rules::generic_cost(cost)?)],
    };
    Some((
        spell_effects(
            vec![one(TargetSpecPredicate::Any)],
            vec![targeted_prevention(
                shield_amount(amount)?,
                DamagePreventionRider::RepeatablePayment(PreventionPaymentSpec {
                    mana_cost,
                    amount: paid_amount,
                }),
            )],
            None,
        ),
        "spell.targeted_prevention_with_repeatable_payment",
        "damage.prevention.effect_action",
    ))
}

fn counter_rider(
    announcement: &ir::Announcement,
    recipients: &DamageRecipients,
    amount: &Expr,
    shield: &ir::ResultId,
    delayed: &Operation,
) -> Option<Lowered> {
    if !creature_permanent(single_target(announcement)?)
        || !matches!(
            recipients,
            DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            },))
        )
    {
        return None;
    }
    let Operation::CreateDelayedTrigger {
        event,
        intervening_if: None,
        body,
        start: ir::DelayedStart::Immediately,
        expires: None,
    } = delayed
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        ir::EventSpec::Turn {
            point: ir::TurnPoint::EndStepBegins,
            players: PlayerSet::All,
        }
    ) {
        return None;
    }
    let Operation::PutCounters { placements } = single_operation(body)? else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: Recipients::Objects(objects),
            kind,
            amount: Expr::DamagePreventedBy(prevention),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    if shield.0 != prevention.0 || !first_target(objects) {
        return None;
    }
    Some((
        spell_effects(
            vec![one(creature_target())],
            vec![targeted_prevention(
                shield_amount(amount)?,
                DamagePreventionRider::PutCountersEqualToPrevented {
                    counter: permanents::counter(kind)?,
                    per: 1,
                },
            )],
            None,
        ),
        "spell.targeted_prevention_counter_rider",
        "damage.prevention.target_counter_rider",
    ))
}

fn shield_amount(amount: &Expr) -> Option<NumberExpr> {
    match amount {
        Expr::AnnouncedX => Some(NumberExpr::Variable(NumberVariable::ChosenX)),
        Expr::Constant(amount) if *amount > 0 => Some(NumberExpr::Constant(*amount)),
        _ => None,
    }
}
