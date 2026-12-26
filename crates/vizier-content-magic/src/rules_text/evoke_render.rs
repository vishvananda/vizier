use crate::{AbilityOwner, AbilitySource, DefinitionCatalog};

use super::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &crate::AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.intervening_condition.as_ref())
        != Some(&crate::TriggerConditionDefinition::SourceWasEvoked)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "evoke entry condition",
        ));
    }
    let AbilityOwner::Face(face_id) = source.id else {
        return Err(RulesTextErrorKind::MissingFace);
    };
    let face = catalog
        .face(face_id)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    if let [
        crate::AdditionalCostDefinition::ExileCardFromHand {
            color: Some(color),
            mana_value_x: false,
            count: 1,
        },
    ] = face.evoke_additional_costs.as_slice()
    {
        let color = match color {
            crate::ManaColor::White => "white",
            crate::ManaColor::Blue => "blue",
            crate::ManaColor::Black => "black",
            crate::ManaColor::Red => "red",
            crate::ManaColor::Green => "green",
            crate::ManaColor::Colorless => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "colored evoke exile cost",
                ));
            }
        };
        return Ok(vec![RulesTextToken::Text(format!(
            "Evoke—Exile a {color} card from your hand."
        ))]);
    }
    let cost_id = face
        .evoke_cost
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered evoke cost",
        ))?;
    let cost = catalog
        .cost(cost_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered evoke cost",
        ))?;
    let mut tokens = vec![RulesTextToken::Text("Evoke ".to_owned())];
    if cost.symbols.is_empty() {
        tokens.push(RulesTextToken::Text("{0}".to_owned()));
    }
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    Ok(tokens)
}
