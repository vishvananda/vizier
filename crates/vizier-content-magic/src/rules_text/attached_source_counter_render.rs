use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};
use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

use super::fragments::{TokenBuilder, ability_activation_prefix, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target_group] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached source-counter damage target",
        ));
    };
    if target_group.predicate != TargetPredicate::AttackingOrBlockingCreature {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached source-counter combat target",
        ));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached source-counter activation",
        ))?;
    if !activation.taps_source {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tapped attached source-counter activation",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached source-counter resolution program",
        ))?;
    let [target, aura] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached source-counter parameters",
        ));
    };
    if program.kind != ProgramKind::Resolution
        || aura.value_type != ValueType::Object
        || target.value_type != ValueType::Target
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed attached source-counter parameters",
        ));
    }
    let [
        Operation::ValidateTarget {
            target: validated_target,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: counter_register,
            value,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectReferenceCounterCount,
            inputs: counter_inputs,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached source-counter operations",
        ));
    };
    let counter = crate::CounterKind::from_runtime_tag(*value).ok_or(
        RulesTextErrorKind::InvalidProgramShape("attached source-counter kind"),
    )?;
    if validated_target != target
        || counter_inputs.as_slice() != [*aura, *counter_register]
        || damage_inputs.as_slice() != [*target, *amount]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached source-counter operands",
        ));
    }

    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("This creature deals X damage to target ");
    output.extend(target_phrase(catalog, target_group)?);
    output.text(", where X is the number of ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s on ");
    output.token(RulesTextToken::CardName(face.card_name));
    output.text(".");
    output.extend(super::fragments::activation_suffix(
        catalog, face, activation,
    ));
    Ok(output.finish())
}
