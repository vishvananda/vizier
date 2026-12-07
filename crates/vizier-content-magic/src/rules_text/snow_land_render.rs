use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, RulesTextToken};
use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

use super::fragments::{TokenBuilder, target_phrase};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind};

pub(super) fn render_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render(catalog, face, ability, Rider::Damage)
}

pub(super) fn render_life(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render(catalog, face, ability, Rider::Life)
}

fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    rider: Rider,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one snow-land target"));
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(|| invalid("snow-land resolution program"))?;
    let decoded = decode(program, rider)?;
    if target.predicate
        != crate::TargetPredicate::PermanentTypes(vec![
            catalog
                .registries
                .card_types
                .id_for("Land")
                .ok_or_else(|| invalid("land card type"))?,
        ])
        || target.minimum != 1
        || target.maximum != 1
        || target.chooser != crate::TargetChooser::AbilityController
    {
        return Err(invalid("snow-land target predicate"));
    }
    let mut output = TokenBuilder::default();
    output.text("Destroy target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    if !decoded.regeneration_allowed {
        output.text(" It can't be regenerated.");
    }
    output.text(" If that land was a snow land, ");
    match rider {
        Rider::Damage => {
            output.token(RulesTextToken::CardName(face.card_name));
            output.text(" deals ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(decoded.amount),
                style: NumberStyle::Digits,
            }));
            output.text(" damage to that land's controller.");
        }
        Rider::Life => {
            output.text("you gain ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(decoded.amount),
                style: NumberStyle::Digits,
            }));
            output.text(" life.");
        }
    }
    Ok(output.finish())
}

struct SnowLandRider {
    amount: i64,
    regeneration_allowed: bool,
}

fn decode(program: &Program, rider: Rider) -> Result<SnowLandRider, RulesTextErrorKind> {
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::Query {
            out: snow,
            kind: QueryKind::TargetIsSnow,
            inputs,
        },
        rest @ ..,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("snow-land target and condition"));
    };
    if program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || snow.value_type != ValueType::Bool
        || inputs.as_slice() != [*target]
    {
        return Err(invalid("snow-land query operands"));
    }
    let (controller, rest) = match rider {
        Rider::Damage => {
            let [
                Operation::Query {
                    out: controller,
                    kind: QueryKind::TargetController,
                    inputs,
                },
                rest @ ..,
            ] = rest
            else {
                return Err(invalid("snow-land damage recipient"));
            };
            if program.parameters.as_slice() != [*target] || inputs.as_slice() != [*target] {
                return Err(invalid("snow-land controller query"));
            }
            (*controller, rest)
        }
        Rider::Life => {
            let [parameter, controller] = program.parameters.as_slice() else {
                return Err(invalid("snow-land life recipient"));
            };
            if parameter != target {
                return Err(invalid("snow-land target parameter"));
            }
            (*controller, rest)
        }
    };
    decode_rider(rest, rider, *target, *snow, controller)
}

fn decode_rider(
    operations: &[Operation],
    rider: Rider,
    target: Register,
    snow: Register,
    controller: Register,
) -> Result<SnowLandRider, RulesTextErrorKind> {
    let [
        Operation::ConstInt { out: amount, value },
        Operation::ConstBool {
            out: regeneration,
            value: regeneration_allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = operations
    else {
        return Err(invalid("snow-land destruction and rider"));
    };
    let [
        Operation::ProposeEvent {
            kind,
            inputs: proposal,
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid("snow-land rider proposal"));
    };
    let registers = [target, snow, controller, *amount, *regeneration];
    if controller.value_type != ValueType::Player
        || amount.value_type != ValueType::Int
        || regeneration.value_type != ValueType::Bool
        || *value < 0
        || registers
            .iter()
            .map(|register| register.index)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != registers.len()
        || inputs.as_slice() != [target, *regeneration]
        || *condition != snow
        || !else_operations.is_empty()
        || *kind != rider.proposal_kind()
        || proposal.as_slice() != [controller, *amount]
    {
        return Err(invalid("snow-land rider operands"));
    }
    Ok(SnowLandRider {
        amount: *value,
        regeneration_allowed: *regeneration_allowed,
    })
}

#[derive(Clone, Copy)]
enum Rider {
    Damage,
    Life,
}

impl Rider {
    const fn proposal_kind(self) -> ProposalKind {
        match self {
            Self::Damage => ProposalKind::Damage,
            Self::Life => ProposalKind::LifeChange,
        }
    }
}

const fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
