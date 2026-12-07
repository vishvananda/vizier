//! Web-slinging renders from its typed casting contract, never retained Oracle text.
use super::{RulesTextErrorKind, RulesTextToken, fragments::mana_cost_tokens};
use crate::{AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("web-slinging casting cost");
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Hand]
        || !ability.targets.is_empty()
        || ability.additional_costs
            != [crate::AdditionalCostDefinition::ReturnPermanentsToHand {
                predicate: crate::TargetPredicate::TappedCreature,
                count: crate::NumberExpr::Constant(1),
            }]
    {
        return Err(invalid());
    }
    if let Some(id) = ability.programs.resolution {
        let program = catalog.program(id).ok_or_else(invalid)?;
        if program.operations != [vizier_rules::Operation::Return] {
            return Err(invalid());
        }
    }
    let cost = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.mana_cost)
        .ok_or_else(invalid)?;
    let mut tokens = vec![RulesTextToken::Text("Web-slinging ".to_owned())];
    let mana = mana_cost_tokens(catalog, cost)?;
    if mana.is_empty() {
        tokens.push(RulesTextToken::Text("{0}".to_owned()));
    } else {
        tokens.extend(mana);
    }
    if reminder {
        tokens.push(RulesTextToken::Text(" (You may cast this spell for its web-slinging cost if you also return a tapped creature you control to its owner's hand.)".to_owned()));
    }
    Ok(tokens)
}

/// Render the typed entry payoff without retained Oracle text.
pub(super) fn entry(
    catalog: &DefinitionCatalog,
    face: crate::AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use super::fragments::{TokenBuilder, object_subject};
    use super::misc_render::{TokenQuantity, append_token_creation};
    use super::token::{NumberStyle, NumberToken};
    use vizier_rules::{Operation, ProposalKind};
    let invalid = || RulesTextErrorKind::InvalidProgramShape("web-slinging entry payoff");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.subject != crate::TriggerSubject::Source
        || trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.intervening_condition
            != Some(crate::TriggerConditionDefinition::SourceWasWebSlung)
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if program.operations.iter().any(|op| {
        !matches!(
            op,
            Operation::ConstInt { .. }
                | Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange | ProposalKind::CreateToken,
                    ..
                }
                | Operation::Return
        )
    }) {
        return Err(invalid());
    }
    let decoder = super::decode::ProgramDecoder::new(program)?;
    let [player, amount] = decoder.unique_proposal(ProposalKind::LifeChange)? else {
        return Err(invalid());
    };
    decoder.require_player_parameter(*player)?;
    let life = decoder.integer(*amount)?;
    if life <= 0 {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, if it was cast using web-slinging, you gain ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(life),
        style: NumberStyle::Digits,
    }));
    output.text(" life");
    if let Ok([definition, controller, count]) = decoder.unique_proposal(ProposalKind::CreateToken)
    {
        if controller != player || definition.value_type != vizier_rules::ValueType::Definition {
            return Err(invalid());
        }
        let [token] = ability.token_definitions.as_slice() else {
            return Err(invalid());
        };
        let token = catalog.token(*token).ok_or_else(invalid)?;
        let count = decoder.integer(*count)?;
        if count < 1 {
            return Err(invalid());
        }
        output.text(" and ");
        append_token_creation(
            &mut output,
            catalog,
            face,
            TokenQuantity::Fixed(count),
            token,
            true,
            false,
        )?;
    } else if !ability.token_definitions.is_empty() {
        return Err(invalid());
    }
    output.text(".");
    Ok(output.finish())
}
