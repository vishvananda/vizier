use std::collections::BTreeMap;

use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, QueryKind, ValueType};

use super::{CharacteristicExpression, StaticOperation, StaticProgramError};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [source] = program.parameters.as_slice() else {
        return Ok(None);
    };
    let Some((Operation::Return, before_return)) = program.operations.split_last() else {
        return Ok(None);
    };
    let Some((emission, definitions)) = before_return.split_last() else {
        return Ok(None);
    };
    let Operation::EmitContribution {
        kind: ContributionKind::DefinePowerToughness,
        inputs,
    } = emission
    else {
        return Ok(None);
    };
    let [has_power, power, has_toughness, toughness] = inputs.as_slice() else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.captures.is_empty()
        || source.value_type != ValueType::Object
        || has_power.value_type != ValueType::Bool
        || power.value_type != ValueType::Int
        || has_toughness.value_type != ValueType::Bool
        || toughness.value_type != ValueType::Int
    {
        return Err(StaticProgramError);
    }

    let mut expressions = BTreeMap::new();
    let mut booleans = BTreeMap::new();
    let mut subtypes = BTreeMap::new();
    for operation in definitions {
        let (out, expression) = match operation {
            Operation::ConstBool { out, value } if out.value_type == ValueType::Bool => {
                if booleans.insert(*out, *value).is_some() {
                    return Err(StaticProgramError);
                }
                continue;
            }
            Operation::ConstInt { out, value } if out.value_type == ValueType::Int => {
                (*out, CharacteristicExpression::Constant(*value))
            }
            Operation::ConstSubtype { out, value } if out.value_type == ValueType::Subtype => {
                if value.is_empty() || subtypes.insert(*out, value.clone()).is_some() {
                    return Err(StaticProgramError);
                }
                continue;
            }
            Operation::Query {
                out,
                kind: QueryKind::ObjectCharacteristicCount,
                inputs,
            } if out.value_type == ValueType::Int => {
                let [query_source, selector] = inputs.as_slice() else {
                    return Err(StaticProgramError);
                };
                let Some(CharacteristicExpression::Constant(selector_tag)) =
                    expressions.get(selector)
                else {
                    return Err(StaticProgramError);
                };
                if query_source != source {
                    return Err(StaticProgramError);
                }
                let count = crate::CharacteristicCount::from_runtime_tag(*selector_tag)
                    .ok_or(StaticProgramError)?;
                (*out, CharacteristicExpression::Count(count))
            }
            Operation::Query {
                out,
                kind: QueryKind::ObjectOtherBattlefieldSubtypeCount,
                inputs,
            } if out.value_type == ValueType::Int => {
                let [query_source, subtype] = inputs.as_slice() else {
                    return Err(StaticProgramError);
                };
                if query_source != source {
                    return Err(StaticProgramError);
                }
                let subtype = subtypes.get(subtype).cloned().ok_or(StaticProgramError)?;
                (
                    *out,
                    CharacteristicExpression::OtherBattlefieldSubtype(subtype),
                )
            }
            Operation::Query {
                out,
                kind: QueryKind::ObjectStoredInteger,
                inputs,
            } if out.value_type == ValueType::Int => {
                let [query_source, slot, default] = inputs.as_slice() else {
                    return Err(StaticProgramError);
                };
                let Some(CharacteristicExpression::Constant(slot)) = expressions.get(slot) else {
                    return Err(StaticProgramError);
                };
                let Some(CharacteristicExpression::Constant(default)) = expressions.get(default)
                else {
                    return Err(StaticProgramError);
                };
                if query_source != source {
                    return Err(StaticProgramError);
                }
                let slot = u16::try_from(*slot).map_err(|_| StaticProgramError)?;
                (
                    *out,
                    CharacteristicExpression::StoredInteger {
                        slot,
                        default: *default,
                    },
                )
            }
            Operation::Query {
                out,
                kind: QueryKind::ObjectEntryLifePaid,
                inputs,
            } if out.value_type == ValueType::Int => {
                let [query_source] = inputs.as_slice() else {
                    return Err(StaticProgramError);
                };
                if query_source != source {
                    return Err(StaticProgramError);
                }
                (*out, CharacteristicExpression::EntryLifePaid)
            }
            Operation::CheckedAdd { out, left, right }
                if out.value_type == ValueType::Int
                    && left.value_type == ValueType::Int
                    && right.value_type == ValueType::Int =>
            {
                let left = expressions.get(left).cloned().ok_or(StaticProgramError)?;
                let right = expressions.get(right).cloned().ok_or(StaticProgramError)?;
                (
                    *out,
                    CharacteristicExpression::Add(Box::new(left), Box::new(right)),
                )
            }
            Operation::CheckedSubtract { out, left, right }
                if out.value_type == ValueType::Int
                    && left.value_type == ValueType::Int
                    && right.value_type == ValueType::Int =>
            {
                let left = expressions.get(left).cloned().ok_or(StaticProgramError)?;
                let right = expressions.get(right).cloned().ok_or(StaticProgramError)?;
                (
                    *out,
                    CharacteristicExpression::Subtract(Box::new(left), Box::new(right)),
                )
            }
            _ => return Err(StaticProgramError),
        };
        if expressions.insert(out, expression).is_some() {
            return Err(StaticProgramError);
        }
    }

    let has_power = *booleans.get(has_power).ok_or(StaticProgramError)?;
    let has_toughness = *booleans.get(has_toughness).ok_or(StaticProgramError)?;
    if !has_power && !has_toughness {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::DefinePowerToughness {
        power: has_power
            .then(|| expressions.get(power).cloned().ok_or(StaticProgramError))
            .transpose()?,
        toughness: has_toughness
            .then(|| {
                expressions
                    .get(toughness)
                    .cloned()
                    .ok_or(StaticProgramError)
            })
            .transpose()?,
    }))
}
