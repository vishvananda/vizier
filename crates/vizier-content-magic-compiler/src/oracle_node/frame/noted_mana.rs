use super::{Lowered, Lowering, NodeActivation, NodeBody, NodeCapability, TYPE, ir};

pub(super) fn check(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    activation: &NodeActivation,
    body: &NodeBody,
) -> Lowered<()> {
    if body.restores_linked_exile_mana
        && (activation.authority != crate::ActivationAuthority::Controller
            || !activation.taps_source
            || activation.untaps_source
            || activation.source_disposition != crate::ActivationSourceDisposition::None
            || activation.source_counter_cost.is_none()
            || activation
                .mana_cost
                .as_ref()
                .is_some_and(|cost| !cost.symbols.is_empty())
            || activation.dynamic_mana_cost.is_some()
            || activation.variable_mana_cost_counter.is_some()
            || activation.loyalty_cost.is_some()
            || activation
                .zones
                .as_deref()
                .is_some_and(|zones| zones != [crate::AbilityZone::Battlefield])
            || !activation.additional_costs.is_empty()
            || !body.targets.is_empty()
            || body.modes.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("linked mana source after payment"),
        ));
    }
    if body.notes_paid_mana_kind {
        let one_mana = activation.mana_cost.as_ref().is_some_and(|cost| {
            matches!(
                cost.symbols.as_slice(),
                [crate::ManaSymbol::Generic(1) | crate::ManaSymbol::Kind(_)]
            )
        });
        let simple_counter = body.program.operations.iter().all(|op| {
            matches!(
                op,
                vizier_rules::Operation::ConstInt { .. }
                    | vizier_rules::Operation::ValidateTarget { .. }
                    | vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CounterChange,
                        ..
                    }
                    | vizier_rules::Operation::Return
            )
        }) && body
            .program
            .operations
            .iter()
            .filter(|op| {
                matches!(
                    op,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CounterChange,
                        ..
                    }
                )
            })
            .count()
            == 1;
        if !one_mana
            || !simple_counter
            || activation.authority != crate::ActivationAuthority::Controller
            || activation.dynamic_mana_cost.is_some()
            || activation.source_disposition != crate::ActivationSourceDisposition::None
            || activation.source_counter_cost.is_some()
            || !activation.additional_costs.is_empty()
            || !body.targets.is_empty()
            || body.modes.is_some()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("paid mana kind and source"),
            ));
        }
    }
    if body.reads_noted_mana_kind
        && (activation.authority != crate::ActivationAuthority::Controller
            || activation.source_disposition != crate::ActivationSourceDisposition::None
            || !activation.taps_source
            || activation
                .mana_cost
                .as_ref()
                .is_some_and(|cost| !cost.symbols.is_empty())
            || !activation.additional_costs.is_empty()
            || activation.source_counter_cost.is_none())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("noted mana source after payment"),
        ));
    }
    Ok(())
}
