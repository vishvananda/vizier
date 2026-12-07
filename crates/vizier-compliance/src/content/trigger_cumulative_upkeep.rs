use super::{
    EffectSpec, StructuredAbility, TriggerControllerScope, TriggerPlayer, ability_ordinal,
    fixed_mana_cost, positive_i64_operand, rule_key_operand, step_trigger_with_resolution_ast,
};
use crate::ComplianceError;
use vizier_content_magic::{
    CounterKind, ResolutionNumberExpression, ResolutionPaymentCostSpec, ResolutionPaymentOutcome,
    ResolutionPaymentRepetition, ResolutionPaymentSpec,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let cost = match operation.operation_key.as_str() {
        "local_cumulative_upkeep_mana" => ResolutionPaymentCostSpec::PerSourceCounter {
            cost: fixed_mana_cost(&operation.operands)?,
            counter: CounterKind::Age,
        },
        "local_cumulative_upkeep_life" => {
            let [amount] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "cumulative life cost needs amount",
                ));
            };
            let amount = u16::try_from(positive_i64_operand(amount, "cumulative life cost")?)
                .map_err(|_| ComplianceError::invalid("cumulative life cost exceeds u16"))?;
            ResolutionPaymentCostSpec::PerSourceCounterLife {
                amount,
                counter: CounterKind::Age,
            }
        }
        "local_cumulative_upkeep_counter" => {
            let [kind, amount] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "cumulative counter cost needs kind and amount",
                ));
            };
            let placed_counter = match rule_key_operand(kind) {
                Some("minus_one_minus_one") => CounterKind::MinusOneMinusOne,
                Some("plus_one_plus_one") => CounterKind::PlusOnePlusOne,
                _ => {
                    return Err(ComplianceError::invalid(
                        "unsupported cumulative counter kind",
                    ));
                }
            };
            let amount = u16::try_from(positive_i64_operand(amount, "cumulative counter cost")?)
                .map_err(|_| ComplianceError::invalid("cumulative counter cost exceeds u16"))?;
            ResolutionPaymentCostSpec::PerSourceCounterPlacement {
                counter: CounterKind::Age,
                placed_counter,
                amount,
            }
        }
        _ => return Ok(None),
    };
    let payment = ResolutionPaymentSpec {
        cost,
        payer: TriggerPlayer::AbilityController,
        effect_on: ResolutionPaymentOutcome::Declined,
        repetition: ResolutionPaymentRepetition::Once,
        preparation_effects: vec![EffectSpec::ChangeSourceCounters {
            counter: CounterKind::Age,
            amount: ResolutionNumberExpression::Constant(1),
            maximum: None,
        }],
        alternate_effects: Vec::new(),
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: step_trigger_with_resolution_ast(
            TriggerControllerScope::SourceController,
            Some(payment),
            None,
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
        ),
    }))
}
