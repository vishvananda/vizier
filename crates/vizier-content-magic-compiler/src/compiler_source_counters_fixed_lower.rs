//! Lower fixed counter mutations and source-count damage.
use super::{
    CounterChangeAmount, EffectRecipient, EffectSpec, Program, ProgramKind, RestrictionKind,
    attached_damage, attached_player_damage, fixed_entry_counter_program,
    object_value_counter_change_program, programs, set_change_by_source_counters_program,
    source_counter_change_program, source_counter_clear_program,
    target_counter_change_by_mana_value_program, variable_entry_counter_program,
};

pub(super) fn lower_fixed_counter_effect(
    effect: &EffectSpec,
    kind: crate::AbilityKind,
) -> Option<Program> {
    match effect {
        EffectSpec::EntersWithVariableCounters { counter } => {
            Some(variable_entry_counter_program(*counter))
        }
        EffectSpec::StaticCounterBackedSelfPrevention { counter } => {
            Some(crate::compiler_effects::constant_restriction_program(
                vec![counter.runtime_tag()],
                RestrictionKind::CounterBackedSelfPrevention,
            ))
        }
        EffectSpec::EntersWithCounters { counter, count } => match count {
            crate::EntryCounterAmount::Expression(crate::NumberExpr::Constant(count)) => Some(
                fixed_entry_counter_program(*counter, u32::try_from(*count).ok()?),
            ),
            crate::EntryCounterAmount::Counted { count, offset } => Some(
                crate::compiler_entry_counter_quantity::lower(*counter, count, *offset),
            ),
            crate::EntryCounterAmount::Expression(_) => None,
        },
        EffectSpec::ChangeSourceCounters {
            counter,
            amount,
            maximum,
        } => match amount {
            crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
                if maximum.is_none() =>
            {
                Some(object_value_counter_change_program(*counter, kind))
            }
            crate::ResolutionNumberExpression::Constant(value) => {
                Some(source_counter_change_program(
                    *counter,
                    Some(*value),
                    maximum.map(i64::from),
                    if kind == crate::AbilityKind::Triggered {
                        ProgramKind::TriggerResolution
                    } else {
                        ProgramKind::Resolution
                    },
                ))
            }
            crate::ResolutionNumberExpression::ResolutionVariable { .. } => {
                Some(source_counter_change_program(
                    *counter,
                    None,
                    maximum.map(i64::from),
                    if kind == crate::AbilityKind::Triggered {
                        ProgramKind::TriggerResolution
                    } else {
                        ProgramKind::Resolution
                    },
                ))
            }
            crate::ResolutionNumberExpression::SourceCounterCount {
                counter: amount_counter,
            } if maximum.is_none() && amount_counter == counter => {
                Some(source_counter_clear_program(*counter, kind))
            }
            _ => None,
        },
        EffectSpec::SetChangeBySourceCounters {
            counter,
            proposal,
            permanent_types,
            players,
        } => set_change_by_source_counters_program(
            *counter,
            *proposal,
            permanent_types,
            *players,
            if kind == crate::AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
        ),
        EffectSpec::SourceCounterDamage {
            counter,
            recipient: EffectRecipient::Target,
        } if kind == crate::AbilityKind::Triggered => {
            Some(attached_player_damage::program(*counter, true))
        }
        EffectSpec::SourceCounterDamage {
            counter,
            recipient: EffectRecipient::Target,
        } => Some(programs::source_counter_target_damage(
            *counter,
            if kind == crate::AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
        )),
        EffectSpec::SourceCounterDamage {
            counter,
            recipient: EffectRecipient::ActivePlayer,
        } if kind == crate::AbilityKind::Triggered => {
            Some(attached_player_damage::program(*counter, false))
        }
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount:
                crate::NumberExpr::Extension(crate::NumberQuery::GrantingObjectCounterCount(counter)),
            recipient: EffectRecipient::Target,
        }) => Some(attached_damage::program(
            *counter,
            if kind == crate::AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
        )),
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: CounterChangeAmount::AdditionalCostObjectPower,
            recipient: EffectRecipient::Source,
        }) => Some(crate::compiler_station_counters::lower(*counter)),
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: CounterChangeAmount::RemoveAll,
            recipient: EffectRecipient::Source,
        }) => Some(programs::remove_all_source_counters(
            *counter,
            if kind == crate::AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
        )),
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: CounterChangeAmount::TargetManaValue,
            recipient: EffectRecipient::Target,
        }) => Some(target_counter_change_by_mana_value_program(
            *counter,
            if kind == crate::AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
        )),
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount,
            recipient:
                EffectRecipient::Source | EffectRecipient::Target | EffectRecipient::AttachedObject,
        }) => Some(source_counter_change_program(
            *counter,
            match amount {
                CounterChangeAmount::Fixed(value) => Some(*value),
                CounterChangeAmount::RecipientCount => return None,
                CounterChangeAmount::SourceCount
                | CounterChangeAmount::TargetManaValue
                | CounterChangeAmount::SourcePower
                | CounterChangeAmount::AdditionalCostObjectPower
                | CounterChangeAmount::PreventedDamage { .. }
                | CounterChangeAmount::RemoveAll => None,
            },
            None,
            if kind == crate::AbilityKind::Triggered {
                ProgramKind::TriggerResolution
            } else {
                ProgramKind::Resolution
            },
        )),
        EffectSpec::PutSourceCountersUpToActivationX { counter, maximum } => {
            Some(source_counter_change_program(
                *counter,
                None,
                Some(i64::from(*maximum)),
                ProgramKind::Resolution,
            ))
        }
        _ => None,
    }
}
