use crate::{AbilityDefId, TermCase};

use super::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};

pub(super) fn render_group(
    renderer: &super::RulesTextRenderer<'_>,
    ability_ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    if ability_ids.len() < 2 {
        return Ok(None);
    }
    let mut qualities = Vec::with_capacity(ability_ids.len());
    for id in ability_ids {
        let ability = renderer
            .catalog
            .ability(*id)
            .ok_or(RulesTextErrorKind::MissingAbility)?;
        let block = renderer.render_ability(ability)?;
        let [RulesTextToken::Text(prefix), quality] = block.tokens.as_slice() else {
            return Ok(None);
        };
        match quality {
            RulesTextToken::Color(_, TermCase::Lowercase) => {}
            RulesTextToken::Text(word) if word == "artifacts" => {}
            _ => return Ok(None),
        }
        if prefix != "Protection from " {
            return Ok(None);
        }
        qualities.push(quality.clone());
    }
    let mut tokens = vec![RulesTextToken::Text("Protection from ".to_owned())];
    for (index, quality) in qualities.into_iter().enumerate() {
        if index != 0 {
            tokens.push(RulesTextToken::Text(" and from ".to_owned()));
        }
        tokens.push(quality);
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens,
    }))
}
