//! Canonical hashes of source and object counter effects.
use super::{hash_number, hash_permanent_types, hash_proposal_kind};
use vizier_core::CanonicalHasher;

pub(super) fn hash_source_counter_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    match effect {
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional,
            counter: None,
            amount,
            recipient,
        }) => {
            hash.bytes(b"object-counter-selection-all-v1");
            hash.bool(*optional);
            hash_counter_amount(hash, amount);
            super::hash_effect_recipient(hash, *recipient);
        }

        crate::EffectSpec::PutCounterSetBasicLandType { counter, land_type } => {
            super::hash_land_type_counter(hash, *counter, *land_type);
        }
        crate::EffectSpec::EntersWithCounters {
            counter,
            count: crate::EntryCounterAmount::Expression(count),
        } => {
            hash.tag(79);
            hash.i64(counter.runtime_tag());
            if let crate::NumberExpr::Constant(count) = count {
                hash.u32(u32::try_from(*count).expect("admitted fixed entry count"));
            } else {
                hash_number(hash, Some(count));
            }
        }
        crate::EffectSpec::EntersWithCounters {
            counter,
            count: crate::EntryCounterAmount::Counted { count, offset },
        } => {
            use crate::EntryCounterCountSpec;
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_ENTERS_WITH_COUNTED_COUNTERS,
            );
            hash.i64(counter.runtime_tag());
            match count {
                EntryCounterCountSpec::Creatures => hash.tag(1),
                EntryCounterCountSpec::Subtype(subtype) => {
                    hash.tag(2);
                    hash.bytes(subtype.as_bytes());
                }
                EntryCounterCountSpec::CreaturesWithCounter(counter) => {
                    hash.tag(3);
                    hash.i64(counter.runtime_tag());
                }
                EntryCounterCountSpec::CreaturesDiedThisTurn => hash.tag(4),
            }
            hash.u32(*offset);
        }
        crate::EffectSpec::EntersWithVariableCounters { counter } => {
            hash.tag(89);
            hash.i64(counter.runtime_tag());
        }
        crate::EffectSpec::StaticCounterBackedSelfPrevention { counter } => {
            hash.tag(90);
            hash.i64(counter.runtime_tag());
        }
        crate::EffectSpec::ChangeSourceCounters {
            counter,
            amount,
            maximum,
        } => {
            hash.tag(
                if matches!(amount, crate::ResolutionNumberExpression::Constant(_)) {
                    80
                } else {
                    crate::semantic_tag::objects::EFFECT_CHANGE_SOURCE_COUNTERS_WITH_QUANTITY
                },
            );
            hash.i64(counter.runtime_tag());
            if let crate::ResolutionNumberExpression::Constant(amount) = amount {
                hash.i64(*amount);
            } else {
                super::special::hash_resolution_number_expression(hash, amount);
            }
            hash.bool(maximum.is_some());
            if let Some(maximum) = maximum {
                hash.u32(*maximum);
            }
        }
        crate::EffectSpec::SetChangeBySourceCounters {
            counter,
            proposal,
            permanent_types,
            players,
        } => {
            hash.tag(91);
            hash.i64(counter.runtime_tag());
            hash_proposal_kind(hash, *proposal);
            hash_permanent_types(hash, permanent_types);
            hash.bool(*players);
        }
        crate::EffectSpec::SourceCounterDamage { counter, recipient } => {
            hash.tag(92);
            hash.i64(counter.runtime_tag());
            super::hash_effect_recipient(hash, *recipient);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional,
            counter: Some(counter),
            amount,
            recipient,
        }) => {
            if *optional {
                hash.bytes(b"optional-counter-placement-v1");
            }
            hash.tag(crate::semantic_tag::objects::EFFECT_CHANGE_OBJECT_COUNTERS);
            hash.i64(counter.runtime_tag());
            hash_counter_amount(hash, amount);
            super::hash_effect_recipient(hash, *recipient);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::DistributeCounters {
            counter,
            amount,
        }) => {
            hash.tag(crate::semantic_tag::objects::EFFECT_DISTRIBUTE_COUNTERS);
            hash.i64(counter.runtime_tag());
            hash_number(hash, Some(amount));
        }
        crate::EffectSpec::Populate { times } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_POPULATE,
            );
            hash_number(hash, Some(times));
        }
        crate::EffectSpec::PerformBlight { amount } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_BLIGHT,
            );
            hash.u32(u32::from(*amount));
        }
        crate::EffectSpec::TimeTravel { times } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_TIME_TRAVEL,
            );
            hash.u32(u32::from(*times));
        }
        crate::EffectSpec::Proliferate { times } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_PROLIFERATE,
            );
            hash_number(hash, Some(times));
        }
        crate::EffectSpec::PutSourceCountersUpToActivationX { counter, maximum } => {
            hash.tag(81);
            hash.i64(counter.runtime_tag());
            hash.u32(*maximum);
        }
        crate::EffectSpec::AddSourceCountersForCreaturesDiedThisTurn { counter } => {
            hash.tag(82);
            hash.i64(counter.runtime_tag());
        }
        crate::EffectSpec::AddSourceCountersEqualToCapturedDamage { counter } => {
            hash.tag(83);
            hash.i64(counter.runtime_tag());
        }
        crate::EffectSpec::ArmCounterCleanup { counter } => {
            hash.tag(51);
            hash.i64(counter.runtime_tag());
        }
        _ => return false,
    }
    true
}

fn hash_counter_amount(hash: &mut CanonicalHasher, amount: &crate::CounterChangeAmount) {
    match amount {
        crate::CounterChangeAmount::Fixed(value) => hash.i64(*value),
        crate::CounterChangeAmount::SourceCount => hash.tag(5),
        crate::CounterChangeAmount::RecipientCount => hash.bytes(b"counter-recipient-count-v1"),
        crate::CounterChangeAmount::SourcePower => hash.tag(6),
        crate::CounterChangeAmount::TargetManaValue => {
            hash.tag(2);
        }
        crate::CounterChangeAmount::PreventedDamage { per } => {
            hash.tag(1);
            hash.i64(*per);
        }
        crate::CounterChangeAmount::RemoveAll => hash.tag(3),
        crate::CounterChangeAmount::AdditionalCostObjectPower => hash.tag(4),
    }
}
