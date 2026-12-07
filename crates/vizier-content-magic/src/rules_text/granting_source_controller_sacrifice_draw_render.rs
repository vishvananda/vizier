//! Render an Aura granted ability that sacrifices the granting permanent and draws.

use super::fragments::{ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, ActivationAuthority,
    ActivationTiming, DefinitionCatalog,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, Operation, ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("granting source sacrifice draw");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [grantor] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let controller = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let sacrificed = Register::new(3, ValueType::Target);
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || activation.timing != ActivationTiming::Sorcery
        || activation.authority != ActivationAuthority::Controller
        || activation.taps_source
        || activation.source_disposition != crate::ActivationSourceDisposition::None
        || activation.source_counter_cost.is_some()
        || !ability.targets.is_empty()
        || !ability.additional_costs.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_sacrifice.is_some()
        || program.kind != vizier_rules::ProgramKind::Resolution
        || *grantor != Register::new(0, ValueType::Object)
        || !program.captures.is_empty()
        || program.required_capabilities
            != BTreeSet::from([
                Capability::ControllerQuery,
                Capability::CoreAction(ActionKind::SacrificeObject),
                Capability::DrawProposal,
            ])
        || !matches!(
            program.operations.as_slice(),
            [
                Operation::Query {
                    out,
                    kind: QueryKind::Controller,
                    inputs,
                },
                Operation::ConstInt { out: drawn, value: 1 },
                Operation::AsTarget { out: sacrifice_target, input: sacrifice_object },
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    inputs: sacrifice,
                    ..
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: draw,
                },
                Operation::Return,
            ] if *out == controller
                && inputs.as_slice() == [*grantor]
                && *drawn == count
                && *sacrifice_target == sacrificed
                && sacrifice_object == grantor
                && sacrifice.as_slice() == [sacrificed]
                && draw.as_slice() == [controller, count]
        )
    {
        return Err(invalid());
    }
    let mut tokens = ability_activation_prefix(catalog, face, ability)?;
    tokens.push(RulesTextToken::CardName(face.card_name));
    tokens.push(RulesTextToken::Text(
        "'s controller sacrifices it and draws a card.".to_owned(),
    ));
    tokens.extend(activation_suffix(catalog, face, activation));
    Ok(tokens)
}
