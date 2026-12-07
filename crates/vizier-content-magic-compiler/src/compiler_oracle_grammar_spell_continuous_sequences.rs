//! Continuous spell sequences whose target slots and modifiers stay bound.

use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, EffectRecipient, EffectSpec, NumberExpr, PermanentType, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
};

use super::super::{
    Lowered, creature_permanent, first_target, lone_target_slot, single_operation, single_target,
    unannounced,
};

pub(super) fn separate_target_pumps(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Change, Count, Duration, EffectEvaluation, EffectSubjects, Expr, Instruction, ObjectRef,
        ObjectSet, Operation,
    };
    let targets = &announcement.targets;
    if announcement.modes.is_some() || targets.len() < 2 || targets.len() != body.instructions.len()
    {
        return None;
    }
    let mut effects = Vec::with_capacity(targets.len());
    let mut predicates = Vec::with_capacity(targets.len());
    for (position, (target, instruction)) in targets.iter().zip(&body.instructions).enumerate() {
        if usize::from(target.slot.0) != position
            || !matches!(target.count, Count::Exactly(Expr::Constant(1)))
            || target.players.is_some()
            || target.chooser.is_some()
            || target.distribute.is_some()
            || !target.constraints.is_empty()
        {
            return None;
        }
        let Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected:
                        EffectSubjects::Objects(ObjectSet::One(ObjectRef::Target { slot, index: 0 })),
                    changes,
                    duration: Duration::EndOfTurn,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        } = instruction
        else {
            return None;
        };
        if slot.0 != target.slot.0 {
            return None;
        }
        let [
            Change::Pump {
                power: Expr::Constant(power),
                toughness: Expr::Constant(toughness),
            },
        ] = changes.as_slice()
        else {
            return None;
        };
        predicates.push(one(super::creature_filter(target)?));
        effects.push(EffectSpec::Pump {
            power: NumberExpr::Constant(*power),
            toughness: NumberExpr::Constant(*toughness),
            recipient: EffectRecipient::Target,
        });
    }
    Some((
        spell_effects(
            predicates,
            effects,
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "spell.pump_eot",
        "modify.power_toughness_eot",
    ))
}

pub(super) fn temporary_control(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{
        Count, Expr, Instruction::Effect, Operation, PlayerRef::AbilityController, PlayerSet::One,
    };
    let (Effect { operation, .. }, prefix) = instructions.split_last()? else {
        return None;
    };
    super::super::control::temporary_control_haste(prefix)?;
    if let Operation::Scry {
        players: One(AbilityController),
        amount: Expr::Constant(count),
    } = operation
    {
        if !creature_permanent(single_target(announcement)?) {
            return None;
        }
        return Some(crate::compiler_temporary_control::untap_haste_spell(vec![
            crate::compiler_ordered_zones::scry_effect(super::bounded_count(*count)?),
        ]));
    }
    let [first, role] = announcement.targets.as_slice() else {
        return None;
    };
    if announcement.modes.is_some()
        || first.slot.0 != 0
        || role.slot.0 != 1
        || !matches!(first.count, Count::Exactly(Expr::Constant(1)))
        || first.players.is_some()
        || first.chooser.is_some()
        || first.distribute.is_some()
        || !first.constraints.is_empty()
        || !creature_permanent(first)
    {
        return None;
    }
    let (effect, target) = super::super::role_tokens::role_in_slot(operation, role)?;
    if target.minimum != 0
        || target.maximum != 1
        || target.predicate != TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
    {
        return None;
    }
    let (AbilityAst::SpellEffects(mut spell), ..) =
        crate::compiler_temporary_control::untap_haste_spell(vec![effect])
    else {
        return None;
    };
    spell.targets.push(target);
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.temporary_control_and_attached_role",
        "object.create_attached_token",
    ))
}

pub(super) fn modifier_then_role(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{
        Change, Duration, EffectEvaluation, EffectSubjects, Instruction::Effect, ObjectRef,
        Operation,
    };
    let [
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(objects),
                    changes,
                    duration: Duration::EndOfTurn,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
        Effect {
            operation: creation,
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let target = single_target(announcement)?;
    if !first_target(objects)
        || !matches!(
            changes.as_slice(),
            [Change::Pump { .. } | Change::GrantKeyword(_)]
        )
    {
        return None;
    }
    let (AbilityAst::SpellEffects(mut spell), ..) =
        super::super::target_modifiers(super::creature_filter(target)?, changes)?
    else {
        return None;
    };
    let (effect, role_target) = super::super::role_tokens::role_in_slot(creation, target)?;
    if spell.targets.as_slice() != [role_target] {
        return None;
    }
    spell.effects.push(effect);
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.temporary_and_attached_token",
        "object.create_attached_token",
    ))
}

pub(super) fn cant_block_then_goad(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{
        Count, Expr, Instruction::Effect, ObjectKeywordAction, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One, TargetSlot,
    };
    let target = lone_target_slot(announcement)?;
    if target.players.is_some()
        || !creature_permanent(target)
        || !matches!(target.count, Count::UpTo(Expr::Constant(3)))
    {
        return None;
    }
    let [
        Effect { operation, .. },
        Effect {
            operation:
                Operation::KeywordEach {
                    actor: One(AbilityController),
                    action: ObjectKeywordAction::Goad { until: None },
                    objects: ObjectSet::Targets(TargetSlot(0)),
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    creatures_cannot_block(operation).then(crate::compiler_goad::cant_block_then_goad)
}

pub(super) fn any_number_cannot_block(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = lone_target_slot(announcement)?;
    if target.players.is_some()
        || !creature_permanent(target)
        || !matches!(target.count, ir::Count::AnyNumber)
        || !creatures_cannot_block(single_operation(body)?)
    {
        return None;
    }
    let mut group = one(super::creature_filter(target)?);
    group.minimum = 0;
    group.maximum = vizier_rules::MAXIMUM_BOUNDED_ITEMS;
    Some((
        spell_effects(
            vec![group],
            vec![EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::CantBlock,
                recipient: EffectRecipient::Target,
                duration: crate::EffectDuration::UntilEndOfTurn,
            }],
            None,
        ),
        "spell.target_cant_block_this_turn",
        "combat.cant_block_until_end_of_turn",
    ))
}

fn creatures_cannot_block(operation: &ir::Operation) -> bool {
    use ir::{
        Change, Duration, EffectEvaluation, EffectSubjects, ObjectAction, ObjectFilter, ObjectRef,
        ObjectSet, Operation, RuleChange, TargetSlot,
    };
    matches!(
        operation,
        Operation::CreateContinuousEffect {
            source: ObjectRef::Source,
            affected: EffectSubjects::Objects(ObjectSet::Targets(TargetSlot(0))),
            changes,
            duration: Duration::EndOfTurn,
            evaluation: EffectEvaluation::LiveObjects,
        } if matches!(
            changes.as_slice(),
            [Change::Rule(RuleChange::Prohibit(ObjectAction::Block(ObjectFilter::Any)))]
        )
    )
}

pub(super) fn modifier_then_role_each(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{
        Change, Count, Duration, EffectEvaluation, EffectSubjects, Expr, Instruction, ObjectRef,
        ObjectSet, Operation, TargetSlot,
    };
    let target = lone_target_slot(announcement)?;
    if target.players.is_some()
        || !creature_permanent(target)
        || !matches!(
            target.count,
            Count::Between {
                minimum: Expr::Constant(1),
                maximum: Expr::Constant(2)
            }
        )
    {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(ObjectSet::Targets(TargetSlot(0))),
                    duration: Duration::EndOfTurn,
                    evaluation: EffectEvaluation::Snapshot,
                    changes,
                },
            ..
        },
        Instruction::ForEachObject {
            objects: ObjectSet::Targets(TargetSlot(0)),
            binding,
            body,
        },
    ] = instructions
    else {
        return None;
    };
    let [Change::GrantKeyword(keyword)] = changes.as_slice() else {
        return None;
    };
    let mut targets = one(super::super::creature_target());
    targets.maximum = 2;
    let effect =
        super::super::role_tokens::role_for_bound_object(single_operation(body)?, binding)?;
    Some((
        spell_effects(
            vec![targets],
            vec![
                EffectSpec::GrantKeyword {
                    keyword: super::super::super::keywords::granted_flag(keyword)?,
                    recipient: EffectRecipient::Target,
                },
                effect,
            ],
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "spell.temporary_and_attached_token",
        "object.create_attached_token",
    ))
}

pub(super) fn colored_pump_pair(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::Instruction::Effect;
    let [
        Effect {
            operation: first, ..
        },
        Effect {
            operation: second, ..
        },
    ] = instructions
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let (AbilityAst::SpellEffects(mut first), AbilityAst::SpellEffects(second)) =
        (colored_pump(first)?, colored_pump(second)?)
    else {
        return None;
    };
    first.effects.extend(second.effects);
    Some((
        AbilityAst::SpellEffects(first),
        "spell.object_set_pump_pair_eot",
        "continuous.object_set_pump_pair_until_end_of_turn",
    ))
}

fn colored_pump(operation: &ir::Operation) -> Option<AbilityAst> {
    use ir::{
        Change, Duration, EffectEvaluation, EffectSubjects, EventZone, Expr,
        ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One, ZoneScope,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected:
            EffectSubjects::Objects(ObjectSet::Zone {
                kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
                filter: Filter::AllOf(filters),
            }),
        duration: Duration::EndOfTurn,
        evaluation: EffectEvaluation::Snapshot,
        changes,
    } = operation
    else {
        return None;
    };
    if filters.len() != 3
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::ControlledBy(One(AbilityController))))
    {
        return None;
    }
    let (color, negated) = filters.iter().find_map(|filter| match filter {
        Filter::Color(color) => Some((color, false)),
        Filter::Not(inner) => match inner.as_ref() {
            Filter::Color(color) => Some((color, true)),
            _ => None,
        },
        _ => None,
    })?;
    let color = super::super::color(color).filter(|color| *color != crate::ManaColor::Colorless)?;
    let [
        Change::Pump {
            power: Expr::Constant(power),
            toughness: Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let selector = crate::compiler_temporary_pump::color_selector(
        color,
        negated,
        Some(EffectRecipient::AbilityController),
    );
    Some(
        crate::compiler_temporary_pump::object_set_spell(
            crate::MagicCharacteristicSetSelection {
                color: None,
                attacking: false,
                blocking: false,
                exclude_source: false,
                selector: Some(selector),
                relation: crate::MagicCharacteristicSetRelation::Any,
            },
            [
                NumberExpr::Constant(*power),
                NumberExpr::Constant(*toughness),
            ],
            None,
        )
        .0,
    )
}
