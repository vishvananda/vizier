use crate::{DefinitionCatalog, FaceDefId};

use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextError, RulesTextErrorKind,
    RulesTextRenderReport, RulesTextToken,
};

pub(super) fn append(
    catalog: &DefinitionCatalog,
    face_id: FaceDefId,
    report: &mut RulesTextRenderReport,
) {
    let Some(face) = catalog.face(face_id) else {
        return;
    };
    let Some(spectacle) = &face.spectacle_cost else {
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Spectacle".to_owned())];
    {
        let cost_id = *spectacle;
        let Some(cost) = catalog.cost(cost_id) else {
            report.errors.push(RulesTextError {
                card: face.card,
                ability: None,
                mechanic: Some("casting.spectacle".to_owned()),
                kind: RulesTextErrorKind::InvalidProgramShape("registered spectacle cost"),
            });
            return;
        };
        tokens.push(RulesTextToken::Text(" ".to_owned()));
        tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    }
    let position = face
        .spectacle_ordinal
        .and_then(|ordinal| {
            report.blocks.iter().position(|block| {
                super::render_keyword_interleave::face_block_ordinal(catalog, face, &block.source)
                    .is_some_and(|position| position >= ordinal)
            })
        })
        .unwrap_or(report.blocks.len());
    report.blocks.insert(
        position,
        RulesTextBlock {
            source: RulesTextBlockSource::Spectacle(face_id),
            tokens,
        },
    );
}

/// Render the ordinary typed entry effect with its immutable cost condition.
pub(super) fn entry(
    catalog: &DefinitionCatalog,
    face: crate::AbilitySource<'_>,
    ability: &crate::AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut ordinary = ability.clone();
    let trigger = ordinary
        .trigger
        .as_mut()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "spectacle entry trigger",
        ))?;
    if trigger.intervening_condition != Some(crate::TriggerConditionDefinition::SourceSpectaclePaid)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "spectacle paid condition",
        ));
    }
    trigger.intervening_condition = None;
    let mut tokens = super::trigger_render::render_simple_trigger(catalog, face, &ordinary)?;
    for token in &mut tokens {
        if let RulesTextToken::Text(text) = token
            && text.contains(", ")
        {
            *text = text.replacen(", ", ", if its spectacle cost was paid, ", 1);
            return Ok(tokens);
        }
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "spectacle entry body",
    ))
}
