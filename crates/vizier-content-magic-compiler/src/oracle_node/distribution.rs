//! Rule 608.2d. A distribution over controlled creatures is chosen at
//! resolution. The amount comes from the departing source's last known
//! counters or a death count shared with a preceding life gain.
use super::{
    NodeBody,
    context::{Lowered, Lowering},
    vocabulary,
};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::counter_distribution::{self, DistributionAmount};

pub(super) fn lower(
    lowering: &mut Lowering,
    program: &ir::Program,
    departed: bool,
) -> Option<Lowered<NodeBody>> {
    use ir::{Expr, Instruction::Effect, Operation, PlayerRef};
    let (operation, bound) = match program.instructions.as_slice() {
        [
            ir::Instruction::Optional {
                decider: PlayerRef::AbilityController,
                body,
            },
        ] if departed => {
            let [Effect { operation, .. }] = body.instructions.as_slice() else {
                return None;
            };
            (operation, None)
        }
        [
            Effect {
                operation: Operation::BindValue { value },
                result,
            },
            Effect {
                operation:
                    Operation::GainLife {
                        players: ir::PlayerSet::One(PlayerRef::AbilityController),
                        amount: Expr::BoundValue(gain),
                    },
                ..
            },
            Effect { operation, .. },
        ] if super::values::creature_deaths(value)
            && gain.0 == result.0
            && result.0 != u32::MAX =>
        {
            (operation, Some(result.0))
        }
        _ => return None,
    };
    let Operation::DistributeCounters {
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        kind,
        amount,
        any_number: true,
        required: None,
    } = operation
    else {
        return None;
    };
    if !vocabulary::controlled_creatures(filter) {
        return None;
    }
    let counter = match lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))
    {
        Ok(counter) => counter,
        Err(error) => return Some(Err(error)),
    };
    let quantity = if let Some(result) = bound {
        if !matches!(amount, Expr::BoundValue(slot) if slot.0 == result) {
            return None;
        }
        DistributionAmount::CreatureDeathsWithLifeGain
    } else {
        let Expr::CountCounters {
            recipients,
            kind: Some(donor),
            information: ir::Information::CurrentOrLastKnown,
        } = amount
        else {
            return None;
        };
        if !matches!(
            recipients.as_ref(),
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        ) {
            return None;
        }
        match lowering.field("amount", |lowering| {
            vocabulary::counter_kind(lowering, donor)
        }) {
            Ok(source_kind) if source_kind == counter => DistributionAmount::DepartedSourceCounters,
            Ok(_) => return None,
            Err(error) => return Some(Err(error)),
        }
    };
    Some(Ok(NodeBody::from_program(counter_distribution::program(
        counter, quantity,
    ))))
}

/// Each affected creature supplies its own nonnegative amount before
/// the simultaneous counter event. No selection runs inside the loop.
pub(super) fn each(program: &ir::Program) -> Option<NodeBody> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::PutCountersEach {
                    objects,
                    kind,
                    amount:
                        ir::Expr::ObjectProperty {
                            object: ir::ObjectRef::Affected,
                            property,
                            information: ir::Information::CurrentOrLastKnown,
                        },
                    up_to: false,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if !super::event_becomes_target::other_controlled_creature(objects.battlefield_filter()?) {
        return None;
    }
    let amount = if matches!(property, ir::Property::Toughness) {
        crate::ObjectNumericValue::Toughness
    } else if matches!(property, ir::Property::Power) {
        crate::ObjectNumericValue::Power
    } else if matches!(property, ir::Property::ManaValue) {
        crate::ObjectNumericValue::ManaValue
    } else {
        return None;
    };
    let mut selection = crate::compiler_temporary_pump::opponents_creatures_selector();
    selection.controller = Some(crate::EffectRecipient::AbilityController);
    selection.exclude_source = true;
    crate::compiler_counter_set::each(vocabulary::resolved_counter(kind)?, amount, &selection)
        .map(NodeBody::from_program)
}
