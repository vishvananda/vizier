//! Canonical graveyard-creature discount program and its strict decoder (CR 601.2f).
use crate::{StaticCostModifier, StaticCostModifierError};
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, Register, RestrictionKind, ValueType,
};

#[must_use]
pub fn cost(amount: u32) -> Program {
    let number = Register::new(0, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: vec![],
        required_capabilities: BTreeSet::from([Capability::CostCalculation]),
        operations: vec![
            Operation::ConstInt {
                out: number,
                value: i64::from(amount),
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::SelfSpellCostReductionPerGraveyardCreature,
                inputs: vec![number],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn decode_cost(
    program: &Program,
) -> Result<StaticCostModifier, StaticCostModifierError> {
    let [
        Operation::ConstInt { value, .. },
        Operation::EmitRestriction {
            kind: RestrictionKind::SelfSpellCostReductionPerGraveyardCreature,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    let generic = u32::try_from(*value)
        .ok()
        .filter(|n| *n > 0)
        .ok_or(StaticCostModifierError)?;
    if program != &cost(generic) {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::SelfSpellReductionPerGraveyardCreature { generic })
}

/// Render the typed cost modifier without a card name or reminder text.
#[must_use]
pub fn render_cost(generic: u32) -> Vec<crate::rules_text::RulesTextToken> {
    use crate::rules_text::RulesTextToken;
    vec![
        RulesTextToken::Text("This spell costs ".into()),
        RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(generic)),
        RulesTextToken::Text(" less to cast for each creature card in your graveyard.".into()),
    ]
}

#[cfg(test)]
#[path = "static_cost_graveyard_tests.rs"]
pub(crate) mod tests;
