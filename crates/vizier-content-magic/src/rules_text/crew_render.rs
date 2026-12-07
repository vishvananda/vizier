use vizier_rules::{DurationKind, ValueType};

use crate::{
    AbilityDefinition, AdditionalCostDefinition, CardTypeChangeMode, DefinitionCatalog,
    PermanentType, StaticOperation, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [
        AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power,
            exclude_source: true,
        },
    ] = ability.additional_costs.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "crew total-power cost",
        ));
    };
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("crew activation"))?;
    let mana_cost = activation.mana_cost.and_then(|id| catalog.cost(id)).ok_or(
        RulesTextErrorKind::InvalidProgramShape("crew has no mana cost"),
    )?;
    if !mana_cost.symbols.is_empty()
        || activation.taps_source
        || activation.source_disposition != crate::ActivationSourceDisposition::None
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "crew's only payment is tapping creatures",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("crew resolution"))?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    let [axis] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("crew type axis"));
    };
    let static_program = catalog
        .program(*axis)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("crew type program"))?;
    let StaticOperation::ChangeCapturedCardTypes {
        target_capture,
        card_types,
        subtype: None,
        type_change: CardTypeChangeMode::RetainExisting,
    } = decode_static_operation(static_program)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("crew type operation"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape("crew type change"));
    };
    decoder.require_capture(target_capture, ValueType::Object)?;
    if card_types.into_iter().flatten().collect::<Vec<_>>()
        != [PermanentType::Artifact, PermanentType::Creature]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "crew adds artifact creature types",
        ));
    }
    let mut output = TokenBuilder::default();
    let threshold = RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(*minimum_power)),
        style: NumberStyle::Digits,
    });
    output.text("Crew ");
    output.token(threshold.clone());
    output.text(" (Tap any number of other untapped creatures you control with total power ");
    output.token(threshold);
    output.text(" or more: This Vehicle becomes an artifact creature until end of turn.)");
    Ok(output.finish())
}
