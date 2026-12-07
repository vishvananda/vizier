//! Per-target costs bind the active spell's announced target group.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{EffectDuration, EffectRecipient, EffectSpec, ManaCostExpr, TargetSpecPredicate};

use super::super::{Lowered, spell_program};

pub(super) fn cost(ability: &ir::Ability) -> Option<ManaCostExpr> {
    let ir::Ability::Casting(ir::CastingRule::AdditionalCost {
        cost,
        optional: false,
        repetition: ir::CostRepetition::TargetsBeyond(1),
    }) = super::semantic(ability)
    else {
        return None;
    };
    let mana = super::super::super::casting::parsed_mana_cost(cost)?;
    (!mana.symbols.contains(&crate::ManaSymbol::Variable)).then_some(mana)
}

pub(super) fn matches_printed_cost(
    clause: &str,
    ability: &ir::Ability,
    cost: &ManaCostExpr,
) -> bool {
    let printed = clause.lines().next().unwrap_or_default();
    let (label, printed) = printed
        .split_once(" — ")
        .map_or((None, printed), |(label, text)| (Some(label), text));
    let expected_label = match ability {
        ir::Ability::WithPresentation { label, .. } => label.as_deref(),
        _ => None,
    };
    if label != expected_label {
        return false;
    }
    let mana = super::super::super::casting::printed_mana(cost);
    printed == format!("This spell costs {mana} more to cast for each target beyond the first.")
}

pub(super) fn spell(ability: &ir::Ability, mana: ManaCostExpr) -> Option<Lowered> {
    use ir::{Change, EffectSubjects, ObjectAction, ObjectFilter, ObjectRef, ObjectSet, Operation};
    let ir::Ability::Spell { announcement, body } = ability else {
        return None;
    };
    let target = super::super::lone_target_slot(announcement)?;
    if !matches!(target.count, ir::Count::AnyNumber) || target.players.is_some() {
        return None;
    }
    match super::super::single_operation(body)? {
        Operation::DealDamage {
            source: ObjectRef::Source,
            recipients: ir::Recipients::Targets(ir::TargetSlot(0)),
            amount: ir::Expr::AnnouncedX,
            rider: Some(ir::DamageRider::DividedEvenly(ir::Rounding::Down)),
            preventable: true,
            additional: additional_damage,
        } if additional_damage.is_empty()
            && matches!(target.kind, ir::TargetKind::DamageRecipient)
            && matches!(target.filter, ObjectFilter::Any) =>
        {
            Some(crate::compiler_damage::evenly_divided_damage(mana))
        }
        Operation::CreateContinuousEffect {
            source: ObjectRef::Source,
            affected: EffectSubjects::Objects(ObjectSet::Targets(ir::TargetSlot(0))),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::LiveObjects,
        } if matches!(target.filter, ObjectFilter::CardType(CardType::Creature))
            && matches!(
                changes.as_slice(),
                [Change::Rule(ir::RuleChange::Prohibit(ObjectAction::Block(
                    ObjectFilter::Any
                )))]
            ) =>
        {
            let predicate = spell_program::creature_filter(target)?;
            Some(cant_block(predicate, mana))
        }
        _ => None,
    }
}

fn cant_block(predicate: TargetSpecPredicate, mana: ManaCostExpr) -> Lowered {
    let mut target = crate::ability_spec::one(predicate);
    target.minimum = 0;
    target.maximum = vizier_rules::MAXIMUM_BOUNDED_ITEMS;
    let mut spell = crate::ability_spec::spell_effects_spec(vec![target], Vec::new());
    spell.target_count_cost_increase = Some(crate::TargetCountCostIncreaseSpec {
        free_targets: 1,
        cost: mana,
    });
    spell.effects = vec![EffectSpec::CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind::CantBlock,
        recipient: EffectRecipient::Target,
        duration: EffectDuration::UntilEndOfTurn,
    }];
    (
        crate::AbilityAst::SpellEffects(spell),
        "spell.target_cant_block_this_turn",
        "combat.cant_block_until_end_of_turn",
    )
}
