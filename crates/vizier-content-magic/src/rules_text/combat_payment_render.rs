use vizier_rules::{ActionKind, ActionSuspension, Operation, ProgramKind, SelectorKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, GrantedKeyword, ManaSymbol,
    StaticOperation, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || ability.programs.continuous.len() != 1
    {
        return Err(invalid("combat first-strike payment metadata"));
    }
    let contribution = ability
        .programs
        .continuous
        .first()
        .and_then(|id| catalog.program(*id))
        .ok_or(invalid("combat first-strike contribution"))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::GrantKeyword {
            target_capture: 0,
            keyword: GrantedKeyword::FirstStrike,
        })
    {
        return Err(invalid("combat first-strike contribution"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("combat first-strike resolution program"))?;
    ProgramDecoder::new(program)?;
    let [ability_parameter] = program.parameters.as_slice() else {
        return Err(invalid("combat first-strike ability parameter"));
    };
    let [
        Operation::ResolveRegion {
            out: battlefield,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: creature_type,
            value: creature_mask,
        },
        Operation::Select {
            out: creatures,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: creature_inputs,
            maximum: creature_maximum,
        },
        Operation::Select {
            out: attacking,
            selector: SelectorKind::ObjectsInSetAttacking,
            inputs: attacking_inputs,
            maximum: attacking_maximum,
        },
        Operation::ConstInt {
            out: flying,
            value: flying_value,
        },
        Operation::Select {
            out: without_flying,
            selector: SelectorKind::ObjectsInSetWithoutKeyword,
            inputs: no_flying_inputs,
            maximum: no_flying_maximum,
        },
        Operation::Select {
            out: targets,
            selector: SelectorKind::TargetsFromObjects,
            inputs: target_inputs,
            maximum: target_maximum,
        },
        Operation::ConstInt {
            out: full_payment,
            value: full_value,
        },
        Operation::ConstInt {
            out: partial_payment,
            value: partial_value,
        },
        Operation::ConstBool {
            out: grant_first_strike,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::CombatTargetPaymentChoice,
            inputs: action_inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid("combat first-strike resolution program"));
    };
    let ActionSuspension::TypedContinuationWithCaptures(action_captures) =
        ActionKind::CombatTargetPaymentChoice.contract().suspension
    else {
        return Err(invalid("combat first-strike capture contract"));
    };
    if program.kind != ProgramKind::Resolution
        || program.captures.as_slice() != action_captures
        || program.captures != contribution.captures
        || ability.captures != program.captures
        || ability_parameter.value_type != ValueType::Ability
        || battlefield.value_type != ValueType::Region
        || creature_type.value_type != ValueType::Int
        || creatures.value_type != ValueType::ObjectSet
        || attacking.value_type != ValueType::ObjectSet
        || flying.value_type != ValueType::Int
        || without_flying.value_type != ValueType::ObjectSet
        || targets.value_type != ValueType::TargetSet
        || full_payment.value_type != ValueType::Int
        || partial_payment.value_type != ValueType::Int
        || grant_first_strike.value_type != ValueType::Bool
        || creature_inputs.as_slice() != [*battlefield, *creature_type]
        || attacking_inputs.as_slice() != [*creatures]
        || no_flying_inputs.as_slice() != [*attacking, *flying]
        || target_inputs.as_slice() != [*without_flying]
        || *creature_mask != i64::from(crate::PermanentType::Creature.runtime_bit())
        || *flying_value != GrantedKeyword::Flying.runtime_tag()
        || *creature_maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || *attacking_maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || *no_flying_maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || *target_maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || action_inputs.as_slice()
            != [
                *ability_parameter,
                *targets,
                *full_payment,
                *partial_payment,
                *grant_first_strike,
            ]
        || *item_bound != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(full_value)
        || full_value != partial_value
    {
        return Err(invalid("typed combat first-strike payment selection"));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(invalid("combat first-strike activation"))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("For each attacking creature without flying, its controller may pay ");
    let amount = u32::try_from(*full_value).map_err(|_| invalid("combat first-strike payment"))?;
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Generic(amount)));
    output.text(". If that player doesn't, creatures you control blocking that creature gain first strike until end of turn.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

const fn invalid(message: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(message)
}
