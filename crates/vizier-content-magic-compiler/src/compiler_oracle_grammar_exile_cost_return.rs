//! A reanimated target gains a counter based on the exact creature exiled to cast it.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{
    Lowered, activation, first_target, permanents, single_operation, single_target, target_move,
    tokens,
};
use crate::{
    AbilityAst, AbilityZone, AdditionalCostSpec, CounterChangeAmount, EffectCondition,
    EffectPrimitive, EffectRecipient, EffectSpec, PermanentType, TargetSpecPredicate,
};

pub(super) fn cost(part: &ir::CostPart) -> Option<AdditionalCostSpec> {
    let ir::CostPart::Move {
        destination:
            ir::MovementDestination::Exile {
                arrival,
                visibility: ir::ExileVisibility::FaceUp,
            },
        selections,
    } = part
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
            objects,
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    (arrival.counters.is_empty()
        && arrival.states.is_empty()
        && objects
            .battlefield_filter()
            .is_some_and(activation::controlled_creatures))
    .then(|| {
        AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerPermanentTypes(vec![
            PermanentType::Creature,
        ]))
    })
}

pub(super) fn spell(
    cost: &AdditionalCostSpec,
    ability: &ir::Ability,
    ordinal: usize,
) -> Option<Lowered> {
    let AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerPermanentTypes(types)) =
        cost
    else {
        return None;
    };
    if types.as_slice() != [PermanentType::Creature] {
        return None;
    }
    let ir::Ability::Spell { announcement, body } = ability else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation: movement @ ir::Operation::Move { objects, .. },
            result,
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !first_target(objects) || !otherwise.instructions.is_empty() {
        return None;
    }
    let (AbilityAst::SpellEffects(mut spell), ..) =
        target_move::spell(single_target(announcement)?, movement)?
    else {
        return None;
    };
    if spell.targets.first()?.predicate
        != (TargetSpecPredicate::SourceControllerZoneCards {
            zone: AbilityZone::Graveyard,
            card_types: vec![PermanentType::Creature],
        })
        || !matches!(spell.effects.as_slice(), [EffectSpec::Primitive(EffectPrimitive::MoveTarget(movement))]
        if *movement == crate::ZoneMoveDestination::SourceControllerBattlefield.into())
    {
        return None;
    }
    let subtype = exiled_subtype(condition, ordinal)?;
    let ir::Operation::PutCounters { placements } = single_operation(then)? else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients:
                ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Result {
                    result: moved,
                    phase: ir::ObjectPhase::After,
                    index: 0,
                })),
            kind,
            amount: ir::Expr::Constant(1),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    if moved.0 != result.0 {
        return None;
    }
    spell.additional_costs.push(cost.clone());
    spell.effects.push(EffectSpec::Conditional {
        condition: EffectCondition::AdditionalCostObjectHasPermanentSubtype(subtype),
        effect: Box::new(EffectSpec::Primitive(
            EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(permanents::counter(kind)?),
                amount: CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Target,
            },
        )),
        otherwise: None,
    });
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.additional_exile_return_target_counter_if_subtype",
        "zone.return_exiled_cost_creature_conditional_counter",
    ))
}

fn exiled_subtype(condition: &ir::Condition, ordinal: usize) -> Option<String> {
    use ir::{Comparison, Condition, Expr, NumberTest, ObjectFilter, ObjectSet};
    let Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: Comparison::Greater,
                value: Expr::Constant(0),
            },
    } = condition
    else {
        return None;
    };
    let ObjectSet::Matching {
        objects,
        filter: ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    let ObjectSet::CostObjects {
        payment: ir::PaymentRef::Casting { ability },
        component,
        view: ir::CostObjectView::Performed,
        phase: ir::ObjectPhase::Before,
    } = objects.as_ref()
    else {
        return None;
    };
    if usize::try_from(*ability).ok()? != ordinal || component.as_slice() != [0] {
        return None;
    }
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::Subtype(subtype),
    ]
    | [
        ObjectFilter::Subtype(subtype),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    Some(tokens::creature_subtype(subtype)?.to_owned())
}
