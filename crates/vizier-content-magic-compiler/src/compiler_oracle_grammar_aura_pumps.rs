//! Temporary changes with an Aura host as the cost or resolution object.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{one, ordinary_activation};
use crate::{
    AbilityAst, AdditionalCostExtension, AdditionalCostSpec, EffectDuration, EffectPrimitive,
    EffectRecipient, EffectSpec, ManaCostExpr, NumberExpr, PermanentType, TargetSpecPredicate,
};

use super::super::{
    Lowered, activation, aura, first_target, single_announced_target, single_operation,
    target_domain, unannounced,
};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: aura::Host,
) -> Option<Lowered> {
    tap_cost_pump(cost, limits, announcement, body, host)
        .or_else(|| white_host_untap(cost, limits, announcement, body, host))
        .or_else(|| power_choice(cost, limits, announcement, body, host))
}

fn white_host_untap(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: aura::Host,
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, ObjectSet};
    let [
        ir::CostPart::ChangeTapState {
            selections,
            symbol: false,
            tapped: true,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            choose: None,
            objects: ObjectSet::One(paid),
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    let ir::ActivationLimits {
        activators: None,
        condition:
            Some(ir::Condition::ObjectMatches {
                object,
                filter: Filter::AllOf(filters),
            }),
        keyword: None,
        modifiers,
        once: false,
        once_each_turn: true,
        sorcery: false,
    } = limits
    else {
        return None;
    };
    let ([Filter::Color(ir::ManaColor::White), Filter::Not(excluded)]
    | [Filter::Not(excluded), Filter::Color(ir::ManaColor::White)]) = filters.as_slice()
    else {
        return None;
    };
    if !host.creature()
        || !attached(paid)
        || !attached(object)
        || !modifiers.is_empty()
        || !matches!(excluded.as_ref(), Filter::Tapped)
        || !matches!(single_operation(body)?, ir::Operation::SetTapped { objects, tapped: false } if first_target(objects))
    {
        return None;
    }
    let target = super::super::single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let Filter::AnyOf(_) = target.filter else {
        return None;
    };
    let types = super::super::target_move::permanent_type_alternatives(&target.filter)?;
    let mut activation = ordinary_activation(
        ManaCostExpr {
            symbols: Vec::new(),
        },
        false,
    );
    activation.tracking = crate::ActivationTracking::OnceEachTurn;
    activation.conditions.push(crate::ActivationCondition {
        value: crate::ActivationConditionValue::AttachedObjectIsWhite,
        comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
        operand: 1,
    });
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![AdditionalCostSpec::Extension(
                AdditionalCostExtension::TapAttachedPermanent,
            )],
            targets: vec![one(TargetSpecPredicate::PermanentTypes(types))],
            mode_choice: None,
            effects: vec![EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::Target,
            }],
            duration: None,
        },
        "activated.untap_target_permanent_types",
        "permanent.set_tapped",
    ))
}

fn tap_cost_pump(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: aura::Host,
) -> Option<Lowered> {
    use ir::{
        Change, EffectSubjects, Expr::Constant, ObjectFilter as Filter, ObjectSet, Operation,
    };
    let [
        ir::CostPart::ChangeTapState {
            selections,
            symbol: false,
            tapped: true,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            choose: None,
            objects: ObjectSet::One(paid),
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    if !attached(paid)
        || !matches!(limits, ir::ActivationLimits {
            activators: None, condition: Some(ir::Condition::ObjectMatches {
                object, filter: Filter::Not(excluded),
            }), keyword: None, modifiers, once: false, once_each_turn: false, sorcery: false,
        } if attached(object) && modifiers.is_empty() && matches!(excluded.as_ref(), Filter::Tapped))
    {
        return None;
    }
    let Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(body)?
    else {
        return None;
    };
    let [
        Change::Pump {
            power: Constant(power),
            toughness: Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    if host.land() && unannounced(announcement) && friendly_attackers(objects) {
        let mut lowered = crate::compiler_activated::object_set_pump::object_set_pump(
            ordinary_activation(
                ManaCostExpr {
                    symbols: Vec::new(),
                },
                false,
            ),
            [
                NumberExpr::Constant(*power),
                NumberExpr::Constant(*toughness),
            ],
            Some(crate::compiler_activated::object_set_pump::source_controller_creatures()),
            true,
            false,
        );
        let AbilityAst::ActivatedEffects {
            additional_costs, ..
        } = &mut lowered.0
        else {
            return None;
        };
        additional_costs.push(AdditionalCostSpec::Extension(
            AdditionalCostExtension::TapAttachedPermanent,
        ));
        return Some(lowered);
    }
    let target = single_announced_target(announcement)?;
    if !first_target(objects)
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let [Filter::CardType(CardType::Creature), qualifier] = filters.as_slice() else {
        return None;
    };
    let (target, syntax) = match qualifier {
        Filter::Blocking if host.land() => (
            TargetSpecPredicate::BlockingCreature,
            "activated.target_pump",
        ),
        Filter::Not(excluded) if host.creature() && only_paid_host(excluded) => (
            TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
                PermanentType::Creature,
            ]),
            "activated.attached_cost_other_creature_pump_eot",
        ),
        _ => return None,
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation: ordinary_activation(
                ManaCostExpr {
                    symbols: Vec::new(),
                },
                false,
            ),
            additional_costs: vec![AdditionalCostSpec::Extension(
                AdditionalCostExtension::TapAttachedPermanent,
            )],
            targets: vec![one(target)],
            mode_choice: None,
            effects: vec![EffectSpec::Pump {
                power: NumberExpr::Constant(*power),
                toughness: NumberExpr::Constant(*toughness),
                recipient: EffectRecipient::Target,
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        syntax,
        "continuous.pump_until_end_of_turn",
    ))
}

fn friendly_attackers(objects: &ir::ObjectSet) -> bool {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return false;
    };
    filters.len() == 3
        && filters
            .iter()
            .any(|filter| matches!(filter, Filter::Attacking))
        && filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
}

fn only_paid_host(filter: &ir::ObjectFilter) -> bool {
    use ir::{CostObjectView, ObjectFilter, ObjectPhase, ObjectRef, ObjectSet, PaymentRef};
    matches!(filter, ObjectFilter::SameObject(ObjectRef::Query { objects, index: 0 })
        if matches!(objects.as_ref(), ObjectSet::CostObjects {
            payment: PaymentRef::Activation, component, view: CostObjectView::Inputs,
            phase: ObjectPhase::Before,
        } if component == &[0]))
}

fn attached(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(attacher) if matches!(attacher.as_ref(), ir::ObjectRef::Source))
}

fn power_choice(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: aura::Host,
) -> Option<Lowered> {
    use ir::{Change, EffectSubjects, Expr, Instruction::Effect, ObjectSet, Operation};
    if !host.creature() || !unannounced(announcement) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::ChoosePowerToughness {
                    options,
                    player: ir::PlayerRef::AbilityController,
                },
            result,
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected: EffectSubjects::Objects(ObjectSet::One(holder)),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        Change::Pump {
            power:
                Expr::ChosenPowerToughness {
                    result: power,
                    toughness: false,
                },
            toughness:
                Expr::ChosenPowerToughness {
                    result: toughness,
                    toughness: true,
                },
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let [a, b] = options.as_slice() else {
        return None;
    };
    if !super::super::attached_effects::resolution_host(holder)
        || result.0 != power.0
        || result.0 != toughness.0
    {
        return None;
    }
    // The resolving Aura ability uses the attachment's last-known host if
    // the Aura departed. The existing attached-object effect retains it.
    Some((
        crate::ability_spec::activated_effects(
            activation::fixed_activation(cost, limits)?,
            Vec::new(),
            vec![EffectSpec::Primitive(
                EffectPrimitive::CharacteristicModifierChoice {
                    alternatives: [*a, *b].map(|(power, toughness)| {
                        vizier_content_text::characteristics::CharacteristicValues::new([
                            NumberExpr::Constant(power),
                            NumberExpr::Constant(toughness),
                        ])
                    }),
                    recipient: EffectRecipient::AttachedObject,
                },
            )],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.attached_pump_choice_eot",
        "continuous.attached_pump_choice_until_end_of_turn",
    ))
}
