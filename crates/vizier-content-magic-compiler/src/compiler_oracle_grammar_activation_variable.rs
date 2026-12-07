//! Preserve the announced X across activation costs and target counts.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{activated_effects, chosen_x, ordinary_activation};
use crate::{
    ActivationSourceDisposition, ActivationSpec, EffectDuration, EffectRecipient, EffectSpec,
    TargetSpecPredicate,
};

use super::{Lowered, lone_target_slot, target_domain, target_move, unrestricted_activation};

pub(super) fn chosen_x_tap_state(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::SetTapped {
        objects: ir::ObjectSet::Targets(ir::TargetSlot(0)),
        tapped,
    } = operation
    else {
        return None;
    };
    let target = battlefield_target_slot(announcement)?;
    if !unrestricted_activation(limits)
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::AnnouncedX))
    {
        return None;
    }
    let activation = chosen_x_activation(cost, limits)?;
    let kind = target_move::type_filter(&target.filter)?;
    Some((
        activated_effects(
            activation,
            vec![chosen_x(TargetSpecPredicate::PermanentTypes(vec![kind]))],
            vec![EffectSpec::SetTapped {
                recipient: EffectRecipient::Target,
                tapped: *tapped,
            }],
            None,
        ),
        "activated.set_tapped",
        "permanent.set_tapped",
    ))
}

pub(super) fn chosen_x_unblockable(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Change, ObjectAction, ObjectFilter as Filter, ObjectRef, ObjectSet, RuleChange};
    if !matches!(operation, ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ObjectSet::Targets(ir::TargetSlot(0))),
        changes, duration: ir::Duration::EndOfTurn, evaluation: ir::EffectEvaluation::LiveObjects,
    } if matches!(changes.as_slice(), [Change::Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(Filter::Any))) ]))
    {
        return None;
    }
    let target = battlefield_target_slot(announcement)?;
    if !matches!(target.count, ir::Count::Exactly(ir::Expr::AnnouncedX)) {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), power]
    | [power, Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    let Filter::Property {
        property: ir::Property::Power,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::Constant(maximum),
            },
    } = power
    else {
        return None;
    };
    if *maximum < 0 {
        return None;
    }
    let (mut activation, sacrifices_source) = match cost.parts.as_slice() {
        [
            prior @ ..,
            ir::CostPart::Sacrifice {
                objects: ObjectSet::One(ObjectRef::Source),
                choose: None,
            },
        ] => (
            chosen_x_activation(
                &ir::Cost {
                    parts: prior.to_vec(),
                },
                limits,
            )?,
            true,
        ),
        _ => (chosen_x_activation(cost, limits)?, false),
    };
    if sacrifices_source {
        activation.source_disposition = ActivationSourceDisposition::Sacrifice;
    }
    Some((
        activated_effects(
            activation,
            vec![chosen_x(TargetSpecPredicate::CreaturePowerAtMost(*maximum))],
            vec![EffectSpec::CantBeBlockedUntilEndOfTurn {
                recipient: EffectRecipient::Target,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_set_cant_be_blocked_eot",
        "combat.cant_be_blocked_until_end_of_turn",
    ))
}

pub(super) fn chosen_x_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
) -> Option<ActivationSpec> {
    if !unrestricted_activation(limits) {
        return None;
    }
    let (symbols, taps_source) = match cost.parts.as_slice() {
        [ir::CostPart::Mana(symbols), ir::CostPart::TapSymbol] => (symbols, true),
        [ir::CostPart::Mana(symbols)] => (symbols, false),
        _ => return None,
    };
    if !symbols
        .iter()
        .any(|symbol| matches!(symbol, ir::ManaSymbol::X))
        || symbols
            .iter()
            .any(|symbol| matches!(symbol, ir::ManaSymbol::Generic(0)))
    {
        return None;
    }
    Some(ordinary_activation(
        super::super::casting::parsed_mana_symbols(symbols)?,
        taps_source,
    ))
}

pub(super) fn battlefield_target_slot(announcement: &ir::Announcement) -> Option<&ir::TargetSpec> {
    let target = lone_target_slot(announcement)?;
    (target.players.is_none()
        && target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        ))
    .then_some(target)
}
