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
    let Some(prowl) = &face.prowl_cost else {
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Prowl".to_owned())];
    {
        let cost_id = *prowl;
        let Some(cost) = catalog.cost(cost_id) else {
            report.errors.push(RulesTextError {
                card: face.card,
                ability: None,
                mechanic: Some("casting.prowl".to_owned()),
                kind: RulesTextErrorKind::InvalidProgramShape("registered prowl cost"),
            });
            return;
        };
        tokens.push(RulesTextToken::Text(" ".to_owned()));
        tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    }
    let position = face
        .prowl_ordinal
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
            source: RulesTextBlockSource::Prowl(face_id),
            tokens,
        },
    );
}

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
            "prowl entry trigger",
        ))?;
    if trigger.intervening_condition != Some(crate::TriggerConditionDefinition::SourceProwlPaid) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "prowl paid condition",
        ));
    }
    trigger.intervening_condition = None;
    if catalog
        .program(
            ordinary
                .programs
                .resolution
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "prowl entry resolution",
                ))?,
        )
        .is_some_and(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::SearchRegion,
                        ..
                    }
                )
            })
        })
    {
        ordinary.trigger = None;
        let mut body = super::misc_render::render_target_library_exile(catalog, face, &ordinary)?;
        if let Some(RulesTextToken::Text(text)) = body.first_mut() {
            text.get_mut(..1).map(str::make_ascii_lowercase);
        }
        let mut tokens = vec![RulesTextToken::Text("When ".into())];
        tokens.extend(super::fragments::source_subject(
            catalog, face, ability, false,
        ));
        tokens.push(RulesTextToken::Text(
            " enters, if its prowl cost was paid, ".into(),
        ));
        tokens.extend(body);
        return Ok(tokens);
    }
    let mut tokens = super::trigger_render::render_simple_trigger(catalog, face, &ordinary)?;
    for token in &mut tokens {
        if let RulesTextToken::Text(text) = token
            && text.contains(", ")
        {
            *text = text.replacen(", ", ", if its prowl cost was paid, ", 1);
            return Ok(tokens);
        }
    }
    Err(RulesTextErrorKind::InvalidProgramShape("prowl entry body"))
}
