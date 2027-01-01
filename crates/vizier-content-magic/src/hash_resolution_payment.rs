//! Canonical payment costs retain their stable tags, including reflexive companions.
use super::{
    CanonicalHasher, hash_option_ability_zone, hash_option_dense_id,
    hash_resolution_number_expression, hash_resolution_selection, hash_selection_predicate,
    hash_trigger_player,
};

pub(super) fn hash_resolution_payment(
    hash: &mut CanonicalHasher,
    payment: Option<&crate::ResolutionPaymentDefinition>,
) {
    let Some(payment) = payment else {
        hash.bool(false);
        return;
    };
    hash.bool(true);
    match &payment.cost {
        crate::ResolutionPaymentCost::FixedReflexive {
            cost,
            reflexive_ordinal,
        } => {
            hash.tag(22);
            hash.u32(cost.index());
            hash.u32(*reflexive_ordinal);
        }
        crate::ResolutionPaymentCost::PlayerCounters {
            counter,
            minimum,
            reflexive_ordinal,
        } => super::reflexive_payment::player(hash, *counter, *minimum, *reflexive_ordinal),
        crate::ResolutionPaymentCost::CostList { mana, parts } => {
            hash.tag(29);
            super::hash_option_dense_id(hash, *mana);
            super::additional_costs::hash(hash, parts);
        }
        crate::ResolutionPaymentCost::Fixed(cost) => {
            hash.tag(1);
            hash.u32(cost.index());
        }
        crate::ResolutionPaymentCost::AnyAmount => hash.tag(2),
        crate::ResolutionPaymentCost::AnyLife { optional } => {
            hash.tag(30);
            hash.bool(*optional);
        }
        crate::ResolutionPaymentCost::SourceCounters { counter, amount } => {
            hash.tag(8);
            hash.i64(counter.runtime_tag());
            hash_resolution_number_expression(hash, amount);
        }
        crate::ResolutionPaymentCost::DynamicGeneric(expression) => {
            hash.tag(6);
            hash_resolution_number_expression(hash, expression);
        }
        crate::ResolutionPaymentCost::PerSelectedPermanent { cost, selection } => {
            hash.tag(if selection.excluded_keywords.is_empty() {
                3
            } else {
                11
            });
            hash.u32(cost.index());
            hash_resolution_selection(hash, selection);
        }
        crate::ResolutionPaymentCost::MoveSelectedPermanents {
            destination,
            selection,
            quantity_variable,
            minimum,
            maximum,
            exact_source_counter,
            mandatory,
        } => {
            if *mandatory {
                hash.tag(24);
            } else {
                hash.tag(
                    match (selection.excluded_keywords.is_empty(), exact_source_counter) {
                        (true, None) => 9,
                        (false, None) => 12,
                        (true, Some(_)) => 13,
                        (false, Some(_)) => 14,
                    },
                );
            }
            hash_option_ability_zone(hash, Some(*destination));
            hash_resolution_selection(hash, selection);
            hash.u32(u32::from(*quantity_variable));
            if exact_source_counter.is_some()
                || *minimum != 0
                || *maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
            {
                hash.u32(u32::from(*minimum));
                hash.u32(u32::from(*maximum));
            }
            if let Some(counter) = exact_source_counter {
                hash.i64(counter.runtime_tag());
            }
        }
        crate::ResolutionPaymentCost::MoveSelectedCards {
            zone,
            owner,
            object,
            count,
            destination,
        } => {
            hash.tag(28);
            hash_option_ability_zone(hash, Some(*zone));
            hash.tag(match owner {
                crate::TargetOwnerRelation::Any => 1,
                crate::TargetOwnerRelation::SourceController => 2,
                crate::TargetOwnerRelation::OpponentOfSourceController => 3,
            });
            hash.bool(object.is_some());
            if let Some(object) = object {
                hash_selection_predicate(hash, object);
            }
            hash.u32(u32::from(*count));
            hash_option_ability_zone(hash, Some(*destination));
        }
        crate::ResolutionPaymentCost::DiscardCards { count } => {
            hash.tag(4);
            hash.u32(u32::from(*count));
        }
        crate::ResolutionPaymentCost::MillCards { count } => {
            hash.tag(25);
            hash.u32(u32::from(*count));
        }
        crate::ResolutionPaymentCost::PerSourceCounter { cost, counter } => {
            hash.tag(5);
            hash.u32(cost.index());
            hash.i64(counter.runtime_tag());
        }
        crate::ResolutionPaymentCost::SourcePowerLife => hash.tag(49),
        crate::ResolutionPaymentCost::PerSourceCounterLife { amount, counter } => {
            hash.tag(15);
            hash.u32(u32::from(*amount));
            hash.i64(counter.runtime_tag());
        }
        crate::ResolutionPaymentCost::PerSourceCounterPlacement {
            counter,
            placed_counter,
            amount,
        } => {
            hash.tag(20);
            hash.i64(counter.runtime_tag());
            hash.i64(placed_counter.runtime_tag());
            hash.u32(u32::from(*amount));
        }
        crate::ResolutionPaymentCost::PerSourceCounterAndLife {
            cost,
            counter,
            life,
        } => {
            hash.tag(16);
            hash.u32(cost.index());
            hash.i64(counter.runtime_tag());
            hash.u32(u32::from(*life));
        }
        crate::ResolutionPaymentCost::FixedPlayerCounters { counter, amount } => {
            hash.tag(26);
            hash.i64(counter.runtime_tag());
            hash.u32(u32::from(*amount));
        }
        crate::ResolutionPaymentCost::Life { amount } => {
            hash.tag(7);
            hash.u32(u32::from(*amount));
        }
        crate::ResolutionPaymentCost::CollectEvidence {
            exile_event_card,
            minimum_mana_value,
            reflexive_ordinal,
        } => {
            hash.tag(if *exile_event_card { 31 } else { 21 });
            hash.u32(u32::from(*minimum_mana_value));
            hash.bool(reflexive_ordinal.is_some());
            if let Some(ordinal) = reflexive_ordinal {
                hash.u32(*ordinal);
            }
        }
        crate::ResolutionPaymentCost::AnteTopCardOfLibrary => hash.tag(10),
    }
    hash_trigger_player(hash, payment.payer);
    hash.tag(match payment.effect_on {
        crate::ResolutionPaymentOutcome::Paid => 1,
        crate::ResolutionPaymentOutcome::Declined => 2,
    });
    hash_option_dense_id(hash, payment.preparation_program);
    hash_option_dense_id(hash, payment.alternate_program);
}
