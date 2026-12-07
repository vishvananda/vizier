//! Battlefield-wide effects and sets formed from announced targets.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, color, single_operation, target_domain, target_move, unannounced};
use crate::{EffectDuration, EffectRecipient, EffectSpec, NumberExpr};

pub(super) fn lower(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let operation = single_operation(body)?;
    if !unannounced(announcement) {
        return destroy_announced(announcement, operation)
            .or_else(|| force_blocks(announcement, operation));
    }
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation,
    } = operation
    else {
        return None;
    };
    let filter = objects.battlefield_filter()?;
    match (evaluation, changes.as_slice(), filter) {
        (
            ir::EffectEvaluation::Snapshot,
            [
                ir::Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
            ],
            filter,
        ) => colored_creature_pump(filter, *power, *toughness),
        (
            ir::EffectEvaluation::LiveObjects,
            [
                ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::Attack(
                    ir::AttackDefenders::Any,
                ))),
            ],
            ir::ObjectFilter::CardType(CardType::Creature),
        ) => Some((
            crate::ability_spec::spell_effects(
                Vec::new(),
                vec![EffectSpec::CreateRuleEffect {
                    rule: vizier_rules::CapturedRuleKind::CantAttack,
                    recipient: EffectRecipient::AbilityController,
                    duration: EffectDuration::UntilEndOfTurn,
                }],
                None,
            ),
            "combat.cant_attack_this_turn",
            "combat.cant_attack_this_turn",
        )),
        (
            ir::EffectEvaluation::Snapshot,
            [ir::Change::LosesAbility(operand)],
            ir::ObjectFilter::CardType(CardType::Creature),
        ) => {
            let ir::Operand::Term {
                family,
                form,
                operands,
            } = operand.as_ref()
            else {
                return None;
            };
            if family != "CheckHasable" || !operands.is_empty() {
                return None;
            }
            let keyword =
                crate::compiler_static::parse_granted_keyword(&form.to_ascii_lowercase())?;
            Some((
                crate::ability_spec::spell_effects(
                    Vec::new(),
                    vec![EffectSpec::StaticSelectedPermanentEffects {
                        selector: crate::compiler_static_selected::global_creature_selector(),
                        effects: vec![crate::StaticPermanentEffect::RemoveKeyword(keyword)],
                    }],
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                "spell.global_keyword_removal_until_end_of_turn",
                "continuous.global_keyword_removal",
            ))
        }
        _ => None,
    }
}

fn colored_creature_pump(filter: &ir::ObjectFilter, power: i64, toughness: i64) -> Option<Lowered> {
    use ir::ObjectFilter;
    let ObjectFilter::AllOf(filters) = filter else {
        return None;
    };
    let mut creature = false;
    let mut scope = None;
    let mut selected_color = None;
    for filter in filters {
        match filter {
            ObjectFilter::CardType(CardType::Creature) if !creature => creature = true,
            ObjectFilter::Color(value) if selected_color.is_none() => {
                selected_color = Some((color(value)?, false));
            }
            ObjectFilter::Not(filter) if selected_color.is_none() => {
                let ObjectFilter::Color(value) = filter.as_ref() else {
                    return None;
                };
                selected_color = Some((color(value)?, true));
            }
            ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                if scope.is_none() =>
            {
                scope = Some(EffectRecipient::AbilityController);
            }
            _ => return None,
        }
    }
    let (color, negated) = selected_color?;
    if !creature || color == crate::ManaColor::Colorless {
        return None;
    }
    let selector = crate::compiler_temporary_pump::color_selector(color, negated, scope);
    Some(crate::compiler_temporary_pump::object_set_spell(
        crate::MagicCharacteristicSetSelection {
            color: None,
            attacking: false,
            blocking: false,
            exclude_source: false,
            selector: Some(selector),
            relation: crate::MagicCharacteristicSetRelation::Any,
        },
        [NumberExpr::Constant(power), NumberExpr::Constant(toughness)],
        None,
    ))
}

fn destroy_announced(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Count, Expr, ObjectFilter, ObjectKind, ObjectRef, Operation};
    let Operation::Destroy {
        objects,
        regeneration,
    } = operation
    else {
        return None;
    };
    let ObjectFilter::AnyOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    let count = announcement.targets.len();
    if announcement.modes.is_some()
        || count < 2
        || count != filters.len()
        || count > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return None;
    }
    let targets = announcement.targets.iter().enumerate().map(|(slot, target)| {
        let slot = u16::try_from(slot).ok()?;
        if target.slot.0 != slot || target.distribute.is_some() || target.chooser.is_some()
            || !target.constraints.is_empty() || target.players.is_some()
            || !target_domain(target, &ObjectKind::Permanent, ir::EventZone::Battlefield)
            || !filters.iter().any(|filter| matches!(filter, ObjectFilter::SameObject(ObjectRef::Target { slot: actual, index: 0 }) if actual.0 == slot))
        {
            return None;
        }
        let minimum = match target.count {
            Count::Exactly(Expr::Constant(1)) => 1,
            Count::UpTo(Expr::Constant(1)) => 0,
            _ => return None,
        };
        let predicate = target_move::destruction_filter(&target.filter)
            .or_else(|| super::super::spell_program::creature_filter(target))?;
        let mut target = crate::ability_spec::one(predicate);
        target.minimum = minimum;
        Some(target)
    }).collect::<Option<Vec<_>>>()?;
    Some(crate::compiler_destruction::destroy_announced_targets(
        targets,
        *regeneration,
    ))
}

fn force_blocks(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<Lowered> {
    use ir::{
        Change, EffectSubjects, ObjectAction, ObjectFilter, PlayerRef, PlayerSet, RuleChange,
    };
    let target = super::super::single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::ControlledBy(PlayerSet::Matching { binding, condition }),
    ]
    | [
        ObjectFilter::ControlledBy(PlayerSet::Matching { binding, condition }),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(condition.as_ref(), ir::Condition::PlayerState {
        player: PlayerRef::Bound(player),
        state: ir::PlayerState::PossibleDefender,
    } if player.0 == binding.0)
    {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
    else {
        return None;
    };
    (super::super::first_target(objects)
        && matches!(
            changes.as_slice(),
            [
                Change::Rule(RuleChange::BlockCapacity(ir::BlockCapacity::Unlimited)),
                Change::Rule(RuleChange::RequireCombat {
                    action: ObjectAction::Block(ObjectFilter::Any),
                    amount: ir::RequirementAmount::Each,
                }),
            ]
        ))
    .then(crate::compiler_combat_assignment::force_blocks)
}
