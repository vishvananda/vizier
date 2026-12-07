//! One-shot damage replacements bound to a resolution-time source choice.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, DamagePreventionAmount, DamagePreventionSubject, DamageReplacementAmount,
    DamageReplacementOutcome, DamageSourceSpec, EffectPlayer, EffectPrimitive, EffectRecipient,
    EffectSpec, NumberExpr, PreventedDamageKind, TargetChooser, TargetSpec, ability_spec::one,
};

use super::super::{Lowered, activation, color, creature_permanent, creature_target, unannounced};
use super::{damage_replacement, prevent};
use ir::{
    DamageKind, DamageRecipients, EventChange, Expr, ObjectFilter, ObjectKind, ObjectPhase,
    ObjectRef, ObjectSet, PlayerRef, PlayerSet, Recipients, TargetSlot,
};

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    creature_host: bool,
) -> Option<Lowered> {
    let [
        ir::Instruction::Effect {
            result: choice,
            operation:
                ir::Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    count,
                    objects,
                    constraints,
                },
        },
        ir::Instruction::Effect { operation, .. },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (event, ir::ReplacementLimit::NextOccurrence, change) = damage_replacement(operation)?
    else {
        return None;
    };
    let (source, unblocked_at_damage) = match &event.sources {
        ObjectFilter::AllOf(filters) => match filters.as_slice() {
            [ObjectFilter::State(ir::ObjectState::Unblocked), source]
            | [source, ObjectFilter::State(ir::ObjectState::Unblocked)] => (source, true),
            _ => return None,
        },
        source => (source, false),
    };
    let ObjectFilter::SameObject(ObjectRef::Result {
        result,
        phase,
        index: 0,
    }) = source
    else {
        return None;
    };
    if !constraints.is_empty() || result.0 != choice.0 {
        return None;
    }
    let (effect, target, syntax, mechanic) = match (
        objects,
        count,
        phase,
        &event.source_kind,
        &event.kind,
        unblocked_at_damage,
    ) {
        (
            ObjectSet::DamageSources(filter),
            ir::Count::Exactly(Expr::Constant(1)),
            ObjectPhase::Before,
            ObjectKind::Any,
            DamageKind::Any,
            false,
        ) => chosen_damage_source(
            announcement,
            filter,
            &event.recipients,
            change,
            creature_host,
        )?,
        (
            ObjectSet::Zone {
                kind: ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: ObjectFilter::AllOf(filters),
            },
            ir::Count::AsManyAsCan(Expr::Constant(1)),
            ObjectPhase::After,
            ObjectKind::Permanent,
            DamageKind::Combat,
            true,
        ) if matches!(
            filters.as_slice(),
            [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::State(ir::ObjectState::Unblocked)
            ] | [
                ObjectFilter::State(ir::ObjectState::Unblocked),
                ObjectFilter::CardType(CardType::Creature)
            ]
        ) =>
        {
            let EventChange::PreventDamage(ir::DamagePrevention::AllBut(Expr::Constant(
                unprevented,
            ))) = change
            else {
                return None;
            };
            if *unprevented < 0
                || !unannounced(announcement)
                || !matches!(
                    &event.recipients,
                    DamageRecipients::Players(PlayerSet::One(PlayerRef::AbilityController))
                )
            {
                return None;
            }
            (
                prevent(
                    DamagePreventionAmount::AllBut(NumberExpr::Constant(*unprevented)),
                    DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
                    DamageSourceSpec::ChosenUnblockedCreature,
                    PreventedDamageKind::Combat,
                ),
                None,
                "activated.chosen_unblocked_combat_prevention",
                "damage.prevention.chosen_unblocked_combat",
            )
        }
        _ => return None,
    };
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: target.into_iter().collect(),
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

type ChosenEffect = (EffectSpec, Option<TargetSpec>, &'static str, &'static str);

fn chosen_damage_source(
    announcement: &ir::Announcement,
    filter: &ObjectFilter,
    recipient: &DamageRecipients,
    change: &EventChange,
    creature_host: bool,
) -> Option<ChosenEffect> {
    let any = DamageSourceSpec::Chosen { color: None };
    match (recipient, filter, change) {
        (
            DamageRecipients::Objects(ObjectFilter::SameObject(host)),
            ObjectFilter::Any,
            EventChange::PreventDamage(ir::DamagePrevention::All),
        ) if creature_host
            && unannounced(announcement)
            && super::super::attached_effects::resolution_host(host) =>
        {
            Some((
                prevent(
                    DamagePreventionAmount::All,
                    DamagePreventionSubject::Recipient(EffectRecipient::AttachedObject),
                    any,
                    PreventedDamageKind::Any,
                ),
                None,
                "activated.chosen_source_attached_object_prevention",
                "damage.prevention.chosen_source_attached_object",
            ))
        }
        (
            DamageRecipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
            _,
            EventChange::PreventDamage(ir::DamagePrevention::All),
        ) if unannounced(announcement) => {
            let (source, syntax, mechanic) = controller_shield_source(filter)?;
            Some((
                prevent(
                    DamagePreventionAmount::All,
                    DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
                    source,
                    PreventedDamageKind::Any,
                ),
                None,
                syntax,
                mechanic,
            ))
        }
        (
            DamageRecipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
            ObjectFilter::Any,
            EventChange::PreventDamage(ir::DamagePrevention::UpTo(Expr::Divide {
                numerator,
                denominator,
                rounding: ir::Rounding::Down,
            })),
        ) if unannounced(announcement)
            && matches!(numerator.as_ref(), Expr::EventAmount)
            && matches!(denominator.as_ref(), Expr::Constant(2)) =>
        {
            Some((
                prevent(
                    DamagePreventionAmount::HalfRoundedDown,
                    DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
                    any,
                    PreventedDamageKind::Any,
                ),
                None,
                "activated.chosen_source_half_prevention",
                "damage.prevention.chosen_source_half",
            ))
        }
        (
            DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Target {
                slot: TargetSlot(0),
                index: 0,
            })),
            ObjectFilter::Any,
            EventChange::PreventDamage(ir::DamagePrevention::All),
        ) => Some((
            prevent(
                DamagePreventionAmount::All,
                DamagePreventionSubject::Recipient(EffectRecipient::Target),
                any,
                PreventedDamageKind::Any,
            ),
            Some(announced_creature(announcement, false)?),
            "activated.chosen_source_prevention_to_target",
            "damage.prevention.chosen_source_target",
        )),
        (
            DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Target {
                slot: TargetSlot(0),
                index: 0,
            })),
            ObjectFilter::Any,
            EventChange::RedirectDamage {
                recipients: Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
                amount: ir::DamageRedirectAmount::All,
            },
        ) => Some((
            replacement(
                EffectRecipient::Target,
                DamageReplacementOutcome::RedirectTo(EffectPlayer::AbilityController),
            ),
            Some(announced_creature(announcement, false)?),
            "activated.chosen_source_damage_redirection",
            "damage.redirection.chosen_source_target_creature",
        )),
        (
            DamageRecipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
            ObjectFilter::Any,
            EventChange::RedirectDamage {
                recipients:
                    Recipients::Objects(ObjectSet::One(ObjectRef::Target {
                        slot: TargetSlot(0),
                        index: 0,
                    })),
                amount: ir::DamageRedirectAmount::All,
            },
        ) => Some((
            replacement(
                EffectRecipient::AbilityController,
                DamageReplacementOutcome::RedirectToOpponentChosenTarget,
            ),
            Some(announced_creature(announcement, true)?),
            "activated.chosen_source_damage_redirection_to_opponent_target",
            "damage.redirection.chosen_source_to_opponent_target",
        )),
        _ => None,
    }
}

fn controller_shield_source(
    filter: &ObjectFilter,
) -> Option<(DamageSourceSpec, &'static str, &'static str)> {
    let source = match filter {
        ObjectFilter::Any => DamageSourceSpec::Chosen { color: None },
        ObjectFilter::Color(value) => DamageSourceSpec::Chosen {
            color: Some(color(value)?),
        },
        ObjectFilter::AnyOf(colors) if colors.len() >= 2 => {
            let mask = colors.iter().try_fold(0, |mask, filter| {
                let ObjectFilter::Color(value) = filter else {
                    return None;
                };
                let bit = color(value)?.runtime_bit();
                (bit != 0 && mask & bit == 0).then_some(mask | bit)
            })?;
            DamageSourceSpec::ChosenColors(mask)
        }
        ObjectFilter::CardType(CardType::Artifact) => {
            return Some((
                DamageSourceSpec::ChosenPermanentType(crate::PermanentType::Artifact),
                "activated.chosen_permanent_type_source_prevention",
                "damage.prevention.chosen_permanent_type_source",
            ));
        }
        _ => return None,
    };
    Some((
        source,
        "activated.chosen_source_prevention",
        "damage.prevention.chosen_source",
    ))
}

fn announced_creature(announcement: &ir::Announcement, by_opponent: bool) -> Option<TargetSpec> {
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    if announcement.modes.is_some()
        || !matches!(target.count, ir::Count::Exactly(Expr::Constant(1)))
        || target.slot.0 != 0
        || target.distribute.is_some()
        || !target.constraints.is_empty()
        || target.players.is_some()
        || !creature_permanent(target)
    {
        return None;
    }
    let mut lowered = one(creature_target());
    match (by_opponent, &target.chooser) {
        (false, None) => {}
        (true, Some(PlayerRef::OneOf(chooser)))
            if matches!(
                chooser.as_ref(),
                PlayerSet::OpponentsOf(PlayerRef::AbilityController)
            ) =>
        {
            lowered.chooser = TargetChooser::OpponentChosenByAbilityController;
        }
        _ => return None,
    }
    Some(lowered)
}

pub(super) fn replacement(
    recipient: EffectRecipient,
    outcome: DamageReplacementOutcome,
) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::ReplaceDamage {
        amount: DamageReplacementAmount::All,
        recipient,
        source: DamageSourceSpec::Chosen { color: None },
        outcome,
    })
}
