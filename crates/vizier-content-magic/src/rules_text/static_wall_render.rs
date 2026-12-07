use crate::{
    AbilitySource, DefinitionCatalog, PermanentType, StaticObjectRelation, StaticSelectorDefinition,
};

use super::fragments::{TokenBuilder, object_subject};
use super::static_render::static_subject;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render_blockable_only_by_walls(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let suffix = if matches!(
        selector,
        Some(selector) if selector.object_relation == StaticObjectRelation::Source
    ) {
        " can't be blocked by non-Wall creatures."
    } else {
        " can't be blocked except by Walls."
    };
    let (mut subject, _) = static_subject(catalog, selector, true)?;
    subject.push(RulesTextToken::Text(suffix.to_owned()));
    Ok(subject)
}

pub(super) fn render_blocker_power_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    minimum_power: i64,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can't be blocked by creatures with power ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(minimum_power),
        style: NumberStyle::Digits,
    }));
    output.text(" or greater.");
    output.finish()
}

pub(super) fn render_opponents_types_enter_tapped(
    permanent_types: &[PermanentType],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let Some(mut text) = render_type_list(permanent_types) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "renderable opponent tapped-entry types",
        ));
    };
    text.push_str(" your opponents control enter tapped.");
    Ok(vec![RulesTextToken::Text(text)])
}

pub(super) fn render_types_enter_tapped(
    permanent_types: &[PermanentType],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if permanent_types.len() < 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "renderable permanent tapped-entry types",
        ));
    }
    let Some(mut text) = render_type_list(permanent_types) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "renderable permanent tapped-entry types",
        ));
    };
    text.push_str(" enter tapped.");
    Ok(vec![RulesTextToken::Text(text)])
}

fn render_type_list(permanent_types: &[PermanentType]) -> Option<String> {
    if permanent_types.is_empty() || permanent_types.windows(2).any(|pair| pair[0] >= pair[1]) {
        return None;
    }
    let names = permanent_types
        .iter()
        .map(|permanent_type| format!("{}s", permanent_type.oracle_name().to_ascii_lowercase()))
        .collect::<Vec<_>>();
    let mut text = if names.len() == 1 {
        names[0].clone()
    } else {
        let mut text = names[..names.len() - 1].join(", ");
        if names.len() > 2 {
            text.push(',');
        }
        text.push_str(" and ");
        text.push_str(&names[names.len() - 1]);
        text
    };
    text.get_mut(..1)
        .expect("ASCII card type")
        .make_ascii_uppercase();
    Some(text)
}

pub(super) fn blocker_type_prohibition_text(
    permanent_types: &[PermanentType],
) -> Result<&'static str, RulesTextErrorKind> {
    match permanent_types {
        [PermanentType::Artifact, PermanentType::Creature] => Ok("artifact creatures"),
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "renderable blocking card types",
        )),
    }
}
