//! Continuous changes composed with a shield, counter placement, or a sacrifice cost.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, AdditionalCostExtension, AdditionalCostSpec, CounterKind, NumberExpr,
    PermanentType, ResolutionObjectSpec, TargetSpecControllerRelation, TargetSpecPredicate,
};

use super::super::{
    Lowered, activation, activation_costs, counters, first_target, single_announced_target,
    single_operation, target_domain, tokens, unannounced, unrestricted_activation,
};

use ir::{Change, EffectSubjects, Expr, Instruction::Effect, ObjectFilter, ObjectRef, Operation};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    clause: Option<&str>,
) -> Option<Lowered> {
    if !unrestricted_activation(limits) {
        return None;
    }
    match body.instructions.as_slice() {
        [Effect { operation, .. }] if unannounced(announcement) => {
            other_subtype_pump(cost, operation, clause)
        }
        [
            Effect {
                operation: first, ..
            },
            Effect {
                operation: second, ..
            },
        ] => {
            let target = single_announced_target(announcement)?;
            if !target_domain(
                target,
                &ir::ObjectKind::Permanent,
                ir::EventZone::Battlefield,
            ) {
                return None;
            }
            let activation = activation::fixed_activation(cost, limits)?;
            match first {
                Operation::PutCounters { .. } if activation.source_disposition.is_sacrifice() => {
                    counter_and_artifact(first, second, &target.filter, activation)
                }
                Operation::CreateReplacement { .. }
                    if !activation.source_disposition.leaves_battlefield() =>
                {
                    toughness_and_prevent(first, second, &target.filter, activation)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn other_subtype_pump(
    cost: &ir::Cost,
    operation: &Operation,
    clause: Option<&str>,
) -> Option<Lowered> {
    use crate::compiler_activated::object_set_pump;

    use ir::ObjectFilter::{AllOf, AnyOf, CardType as Type, Not, SameObject, Subtype};
    let [
        ir::CostPart::TapSymbol,
        ir::CostPart::Sacrifice {
            choose: Some(ir::Count::Exactly(Expr::Constant(1))),
            objects: payment,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let AllOf(payment) = payment.battlefield_filter()? else {
        return None;
    };
    let [AnyOf(types), Not(excluded)] = payment.as_slice() else {
        return None;
    };
    if types.len() < 2 || !matches!(excluded.as_ref(), SameObject(ObjectRef::Source)) {
        return None;
    }
    let mut paid = types
        .iter()
        .map(|filter| {
            let Subtype(kind) = filter else { return None };
            Some(tokens::creature_subtype(kind)?.to_owned())
        })
        .collect::<Option<Vec<_>>>()?;
    // Oracle IR normalizes this union, while the catalog renders the subtype
    // names in their printed order. Only reorder members proved by the AST.
    if let Some((printed_cost, _)) = clause.and_then(|clause| clause.split_once(':')) {
        paid.sort_by_key(|subtype| printed_cost.find(subtype.as_str()).unwrap_or(usize::MAX));
    }
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let AllOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    let [Type(CardType::Creature), Subtype(subtype), Not(excluded)] = filters.as_slice() else {
        return None;
    };
    let [
        Change::Pump {
            power: Expr::Constant(power),
            toughness: Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    if !matches!(excluded.as_ref(), SameObject(ObjectRef::Source)) {
        return None;
    }
    let mut activation = activation_costs::mana_and_tap(&[ir::CostPart::TapSymbol])?;
    activation.resolution_objects = vec![ResolutionObjectSpec::Source];
    let mut resolved = object_set_pump::object_set_pump(
        activation,
        [
            NumberExpr::Constant(*power),
            NumberExpr::Constant(*toughness),
        ],
        Some(object_set_pump::other_subtype_creatures(
            tokens::creature_subtype(subtype)?,
        )),
        false,
        false,
    );
    let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut resolved.0
    else {
        return None;
    };
    additional_costs.push(AdditionalCostSpec::Extension(
        AdditionalCostExtension::SacrificeAnotherPermanent(TargetSpecPredicate::PermanentSubtypes(
            paid,
        )),
    ));
    Some(resolved)
}

fn counter_and_artifact(
    first: &Operation,
    second: &Operation,
    filter: &ObjectFilter,
    activation: crate::ActivationSpec,
) -> Option<Lowered> {
    let (recipient, CounterKind::PlusOnePlusOne, 1) = counters::placement(first)? else {
        return None;
    };
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(affected),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = second
    else {
        return None;
    };
    let ObjectFilter::AllOf(filters) = filter else {
        return None;
    };
    if !first_target(recipient)
        || !first_target(affected)
        || !matches!(
            changes.as_slice(),
            [Change::AddCardType(CardType::Artifact)]
        )
        || !matches!(filters.as_slice(), [ObjectFilter::CardType(CardType::Creature), ObjectFilter::Not(excluded)]
            if matches!(excluded.as_ref(), ObjectFilter::CardType(CardType::Artifact)))
    {
        return None;
    }
    let mut target = crate::compiler_clause_parts::creature_characteristics(
        Vec::new(),
        TargetSpecControllerRelation::Any,
    );
    let TargetSpecPredicate::PermanentCharacteristics { excluded_types, .. } = &mut target else {
        return None;
    };
    excluded_types.push(PermanentType::Artifact);
    Some(crate::compiler_animation::counter_and_artifact(
        activation, target,
    ))
}

fn toughness_and_prevent(
    first: &Operation,
    second: &Operation,
    filter: &ObjectFilter,
    activation: crate::ActivationSpec,
) -> Option<Lowered> {
    use ir::{DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject};
    let Operation::CreateReplacement {
        event:
            ir::ReplacementEvent::Damage(DamageEvent {
                source_kind: ir::ObjectKind::Permanent,
                sources:
                    ObjectFilter::SameObject(ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0,
                    }),
                recipients: DamageRecipients::Any,
                kind: DamageKind::Any,
                grouping: DamageGrouping::SourceRecipient,
                subject: DamageSubject::Recipient,
            }),
        limit: ir::ReplacementLimit::UntilExpired,
        duration: ir::Duration::EndOfTurn,
        body,
    } = first
    else {
        return None;
    };
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = second
    else {
        return None;
    };
    if !first_target(objects)
        || !activation::controlled_creatures(filter)
        || !matches!(
            single_operation(body)?,
            Operation::ModifyEvent {
                change: ir::EventChange::PreventDamage(ir::DamagePrevention::All),
            }
        )
        || !matches!(
            changes.as_slice(),
            [Change::Pump {
                power: Expr::Constant(0),
                toughness: Expr::ObjectProperty {
                    object: ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0
                    },
                    property: ir::Property::ManaValue,
                    information: ir::Information::CurrentOrLastKnown,
                },
            }]
        )
    {
        return None;
    }
    Some(crate::compiler_prevention::target_mana_value_prevention(
        activation,
    ))
}
