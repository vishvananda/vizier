use crate::{AbilityDefinition, DefinitionCatalog, StaticObjectRelation};

use super::super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &crate::StaticSelectorDefinition,
    ability: &AbilityDefinition,
    subject: Option<&str>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(creature) = catalog.registries.card_types.id_for("Creature") else {
        return Ok(None);
    };
    if selector.permanent_types != [creature]
        || selector.object_relation != StaticObjectRelation::AttachedToSource
    {
        return Ok(None);
    }
    let Some(mechanic) = catalog.registries.mechanics.get(ability.mechanic) else {
        return Ok(None);
    };
    if mechanic.external_id != "toxic.combat_damage_poison" {
        return Ok(None);
    }
    let program = ability
        .primary_program()
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "granted toxic program",
        ))?;
    let crate::StaticOperation::Toxic { amount } = crate::decode_static_operation(program)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("granted toxic operation"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "granted toxic operation",
        ));
    };
    let mut tokens = if let Some(subject) = subject {
        vec![RulesTextToken::Text(subject.to_owned())]
    } else {
        let (subject, singular) =
            super::super::super::static_render::static_subject(catalog, Some(selector), true)?;
        if !singular {
            return Ok(None);
        }
        subject
    };
    tokens.extend(toxic_grant_tokens(amount));
    Ok(Some(tokens))
}

fn toxic_grant_tokens(amount: u32) -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(format!(" has toxic {amount}."))]
}

#[cfg(test)]
pub(super) mod tests {
    use super::toxic_grant_tokens;
    use crate::RulesTextToken;

    pub(in crate::rules_text) fn assert_toxic_grants_render_as_a_keyword_without_ability_quotes() {
        assert_eq!(
            toxic_grant_tokens(2),
            vec![RulesTextToken::Text(" has toxic 2.".to_owned())],
        );
    }
}
