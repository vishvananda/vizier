//! Decode the canonical chosen-type resolution, including its locked-recipient contributions.
use super::fragments::{TokenBuilder, append_power_toughness_modifier};
use super::token::{RulesTextErrorKind, TermCase};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, GrantedKeyword, NumberExpr,
    RulesTextToken, StaticOperation,
};
use vizier_rules::Operation;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("chosen creature-type bonus");
    if ability.kind != AbilityKind::Spell
        || !ability.targets.is_empty()
        || !ability.additional_costs.is_empty()
        || ability.trigger.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let Some(Operation::ForEach { operations, .. }) = program.operations.get(7) else {
        return Err(invalid());
    };
    let (
        Some(Operation::ConstInt { value: power, .. }),
        Some(Operation::ConstInt {
            value: toughness, ..
        }),
    ) = (operations.get(1), operations.get(2))
    else {
        return Err(invalid());
    };
    let keyword = match operations.get(6) {
        Some(Operation::ConstInt { value, .. }) => {
            Some(GrantedKeyword::from_runtime_tag(*value).ok_or_else(invalid)?)
        }
        Some(Operation::ConstDuration { .. }) => None,
        _ => return Err(invalid()),
    };
    if *program != crate::chosen_type_pump_program(*power, *toughness, keyword) {
        return Err(invalid());
    }
    let expected = if keyword.is_some() { 2 } else { 1 };
    if ability.programs.continuous.len() != expected {
        return Err(invalid());
    }
    for (index, id) in ability.programs.continuous.iter().enumerate() {
        let decoded = crate::decode_static_operation(catalog.program(*id).ok_or_else(invalid)?)
            .map_err(|_| invalid())?;
        let correct = if index == 0 {
            decoded
                == StaticOperation::ModifyCapturedPowerToughness {
                    target_capture: 0,
                    power_capture: 1,
                    toughness_capture: 2,
                }
        } else {
            decoded
                == StaticOperation::GrantCapturedKeyword {
                    target_capture: 0,
                    keyword_capture: 3,
                }
        };
        if !correct {
            return Err(invalid());
        }
    }
    let mut output = TokenBuilder::default();
    output.text("Choose a creature type. Creatures you control of the chosen type get ");
    append_power_toughness_modifier(
        &mut output,
        NumberExpr::Constant(*power),
        NumberExpr::Constant(*toughness),
    );
    if let Some(keyword) = keyword {
        output.text(" and gain ");
        output.token(RulesTextToken::Keyword(
            catalog
                .registries
                .keywords
                .id_for(keyword.oracle_name())
                .ok_or_else(invalid)?,
            TermCase::Lowercase,
        ));
    }
    output.text(" until end of turn.");
    Ok(output.finish())
}
