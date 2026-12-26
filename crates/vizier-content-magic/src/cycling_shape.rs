//! Exact typed cycling contract for class-template admission.

use std::collections::BTreeSet;

use vizier_rules::{Capability, Operation, ProgramKind, ProposalKind, Register, ValueType};

use crate::ability_contract::unstaged_metadata_except_activation;
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, ActivationAuthority,
    ActivationDefinition, ActivationSourceDisposition, ActivationTiming, ActivationTracking,
    DefinitionCatalog, ManaSymbol,
};

/// Decode ordinary mana cycling: discard this card from hand, then draw one
/// for its ability controller, with no additional cost, choice or effect.
#[must_use]
pub fn decode_cycling(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<Vec<ManaSymbol>> {
    if ability.kind != AbilityKind::Activated
        || !unstaged_metadata_except_activation(ability)
        || ability.active_zones.zones != [AbilityZone::Hand]
        || ability.trigger.is_some()
        || !ability.static_contributions.is_empty()
        || !ability.targets.is_empty()
        || !ability.traits.is_empty()
        || !ability.captures.is_empty()
    {
        return None;
    }
    let activation = ability.activation.as_ref()?;
    let expected = ActivationDefinition {
        loyalty_cost: None,
        mana_cost: activation.mana_cost,
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        variable_mana_cost_value: None,
        taps_source: false,
        untaps_source: false,
        source_disposition: ActivationSourceDisposition::Cycle,
        source_counter_cost: None,
        is_mana_ability: false,
        notes_mana_kind_slot: None,
        mana_kind_choices: Vec::new(),
        mana_spend_restrictions: Vec::new(),
        timing: ActivationTiming::Any,
        conditions: Vec::new(),
        tracking: ActivationTracking::None,
        authority: ActivationAuthority::Controller,
        cost_adjustment: None,
        mana_colors_among: None,
    };
    let cost = &catalog.cost(activation.mana_cost?)?.symbols;
    if **activation != expected
        || cost.is_empty()
        || cost
            .iter()
            .any(|symbol| !matches!(symbol, ManaSymbol::Generic(_) | ManaSymbol::Kind(_)))
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                ..AbilityPrograms::default()
            })
    {
        return None;
    }
    let program = catalog.program(ability.programs.resolution?)?;
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    (program.version == vizier_rules::IR_VERSION
        && program.continuation_version == vizier_rules::CONTINUATION_VERSION
        && program.kind == ProgramKind::Resolution
        && program.parameters == [player]
        && program.captures.is_empty()
        && program.required_capabilities == BTreeSet::from([Capability::DrawProposal])
        && program.operations
            == [
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, count],
                },
                Operation::Return,
            ])
    .then(|| cost.clone())
}
