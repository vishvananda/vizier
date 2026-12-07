//! Lower Teamwork's optional cost and its verified resolution branches.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{
    Lowered, Source, damage, lone_target_slot, observed_pump, single_announced_target,
    spell_program, unannounced,
};
use crate::{
    AbilityAst, EffectCondition, EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec,
    NumberExpr, SpellEffectSpec, TargetSpecPredicate,
};
use spell_program::branches::{branch, draw, draw_count};

pub(in crate::compiler) fn lower(
    ability: &ir::Ability,
    source: Source<'_>,
    body_text: Option<&str>,
) -> Option<Vec<Lowered>> {
    let ir::Ability::CostBranch {
        keyword,
        cost,
        unpaid,
        paid,
    } = super::without_presentation(ability)
    else {
        return None;
    };
    let [ir::CostPart::Teamwork(threshold)] = cost.parts.as_slice() else {
        return None;
    };
    let threshold = u16::try_from(*threshold).ok()?;
    if keyword != "Teamwork" || source.clause? != format!("Teamwork {threshold}") {
        return None;
    }
    let ir::Ability::Spell {
        announcement: unpaid_targets,
        body: unpaid,
    } = unpaid.as_ref()
    else {
        return None;
    };
    let ir::Ability::Spell {
        announcement: paid_targets,
        body: paid,
    } = paid.as_ref()
    else {
        return None;
    };
    let source = Source {
        clause: body_text,
        ..source
    };
    let declaration = crate::compiler_teamwork::declaration(threshold);
    let matching_targets = same(unpaid_targets, paid_targets)?;
    if matching_targets && same(unpaid, paid)? {
        let ordinary = spell_program::lower(unpaid_targets, unpaid, false, source)?;
        return Some(vec![declaration, ordinary]);
    }
    let spell = if matching_targets
        && unannounced(unpaid_targets)
        && let Some(spell) = waived_discard(unpaid, paid)
    {
        spell
    } else {
        additive(unpaid_targets, unpaid, paid_targets, paid, source)?
    };
    Some(vec![
        declaration,
        (
            AbilityAst::SpellEffects(spell),
            "spell.teamwork",
            "spell.teamwork",
        ),
    ])
}

fn additive(
    unpaid_targets: &ir::Announcement,
    unpaid: &ir::Program,
    paid_targets: &ir::Announcement,
    paid: &ir::Program,
    source: Source<'_>,
) -> Option<SpellEffectSpec> {
    let [
        ir::Instruction::Effect {
            operation: base, ..
        },
    ] = unpaid.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation: paid_base,
            ..
        },
        ir::Instruction::Effect {
            operation: bonus, ..
        },
    ] = paid.instructions.as_slice()
    else {
        return None;
    };
    if !same(base, paid_base)? {
        return None;
    }
    let mut spell = if same(unpaid_targets, paid_targets)? {
        ordinary(unpaid_targets, unpaid, source).or_else(|| group_pump(unpaid_targets, base))?
    } else {
        relaxed_exile(unpaid_targets, unpaid, paid_targets, base, source)?
    };
    let bonus = target_controller_damage(bonus)
        .filter(|_| spell.targets.len() == 1)
        .or_else(|| observed_pump::controller_life(bonus))
        .or_else(|| draw_count(bonus).map(draw))?;
    spell
        .effects
        .push(branch(EffectCondition::SpellUsedTeamwork, bonus, None));
    Some(spell)
}

fn ordinary(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<SpellEffectSpec> {
    let (AbilityAst::SpellEffects(spell), ..) =
        spell_program::lower(announcement, body, false, source)?
    else {
        return None;
    };
    Some(spell)
}

fn waived_discard(unpaid: &ir::Program, paid: &ir::Program) -> Option<SpellEffectSpec> {
    let [
        ir::Instruction::Effect {
            operation: base, ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Discard {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(1),
                    random: false,
                },
            ..
        },
    ] = unpaid.instructions.as_slice()
    else {
        return None;
    };
    let count = draw_count(base)?;
    if draw_count(super::single_operation(paid)?)? != count {
        return None;
    }
    Some(crate::ability_spec::spell_effects_spec(
        Vec::new(),
        vec![branch(
            EffectCondition::SpellUsedTeamwork,
            draw(count),
            Some(EffectSpec::Primitive(
                EffectPrimitive::DrawThenDiscardChosen {
                    only_if_drawn: false,
                    optional: false,
                    draw_count: count,
                    discard_count: 1,
                    recipient: EffectRecipient::AbilityController,
                },
            )),
        )],
    ))
}

fn group_pump(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<SpellEffectSpec> {
    let target = lone_target_slot(announcement)?;
    if target.players.is_some()
        || !matches!(
            target.count,
            ir::Count::Between {
                minimum: ir::Expr::Constant(1),
                maximum: ir::Expr::Constant(2)
            }
        )
    {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Targets(ir::TargetSlot(0))),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let (AbilityAst::SpellEffects(mut spell), ..) = crate::compiler_temporary_pump::target_pump(
        spell_program::creature_filter(target)?,
        NumberExpr::Constant(*power),
        NumberExpr::Constant(*toughness),
        None,
        EffectDuration::UntilEndOfTurn,
    ) else {
        return None;
    };
    spell.targets.first_mut()?.maximum = 2;
    Some(spell)
}

fn relaxed_exile(
    unpaid: &ir::Announcement,
    body: &ir::Program,
    paid: &ir::Announcement,
    base: &ir::Operation,
    source: Source<'_>,
) -> Option<SpellEffectSpec> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter, Property};
    if !matches!(
        base,
        ir::Operation::Move {
            destination: ir::MovementDestination::Exile { .. },
            ..
        }
    ) {
        return None;
    }
    let unpaid_target = single_announced_target(unpaid)?;
    let paid_target = single_announced_target(paid)?;
    let ObjectFilter::AllOf(filters) = &unpaid_target.filter else {
        return None;
    };
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::Property {
            property: Property::ManaValue,
            test,
        },
    ]
    | [
        ObjectFilter::Property {
            property: Property::ManaValue,
            test,
        },
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    let NumberTest::Compare {
        comparison: Comparison::LessOrEqual,
        value: Expr::Constant(maximum),
    } = test
    else {
        return None;
    };
    if *maximum < 0
        || !matches!(
            paid_target.filter,
            ObjectFilter::CardType(CardType::Creature)
        )
    {
        return None;
    }
    let mut normalized = unpaid.clone();
    normalized.targets.first_mut()?.filter = paid_target.filter.clone();
    if !same(&normalized, paid)? {
        return None;
    }
    let mut spell = ordinary(paid, body, source)?;
    let [target] = spell.targets.as_mut_slice() else {
        return None;
    };
    let TargetSpecPredicate::PermanentTypes(types) = &target.predicate else {
        return None;
    };
    target.predicate = TargetSpecPredicate::TeamworkConditionalManaValue {
        types: types.clone(),
        maximum: *maximum,
    };
    Some(spell)
}

fn target_controller_damage(operation: &ir::Operation) -> Option<EffectSpec> {
    let (
        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(target))),
        ir::Expr::Constant(amount),
    ) = damage::from_source(operation)?
    else {
        return None;
    };
    (*amount > 0
        && matches!(
            target.as_ref(),
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        ))
    .then_some(EffectSpec::Primitive(EffectPrimitive::DealDamage {
        kind: (),
        amount: NumberExpr::Constant(*amount),
        recipient: EffectRecipient::TargetController,
    }))
}

fn same<T: serde::Serialize>(left: &T, right: &T) -> Option<bool> {
    Some(serde_json::to_vec(left).ok()? == serde_json::to_vec(right).ok()?)
}
