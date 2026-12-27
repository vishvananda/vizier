//! Printed replicate costs, attached to the exact cast-trigger instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReplicateCost<M> {
    Mana(M),
    Energy(u16),
    /// The mana cost of the spell that has the ability.
    SpellMana,
    /// The sacrifice of a creature with this power or greater, for a
    /// casualty that a rule gives to a spell (rule 702.153a).
    Casualty(u16),
}

/// A triggered ability has additional costs only as the parts that one
/// payment of its replicate or squad cost takes beside the mana (rules
/// 702.56a and 702.157a). The parts are those that the engine can repeat.
pub(crate) fn valid_payment_parts(ability: &crate::AbilityDefinition) -> bool {
    if ability.additional_costs.is_empty() {
        return true;
    }
    let elected = ability.trigger.as_ref().is_some_and(|trigger| {
        matches!(
            trigger.captures.as_slice(),
            [
                crate::TriggerCapture::ReplicatePayments(ReplicateCost::Mana(_))
                    | crate::TriggerCapture::SquadPayments(crate::SquadCost::Mana(_))
            ]
        )
    });
    elected
        && ability.additional_costs.iter().all(|part| {
            matches!(
                part,
                crate::AdditionalCostDefinition::TapPermanent(_)
                    | crate::AdditionalCostDefinition::TapPermanentCount { .. }
                    | crate::AdditionalCostDefinition::DiscardChosenCard
            )
        })
}
