use crate::{DefinitionCatalog, FaceDefId};

use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextError, RulesTextErrorKind,
    RulesTextRenderReport, RulesTextToken,
};

/// The keyword of a graveyard cast that shares the flashback face data.
pub(super) fn beam_me_up_keyword(catalog: &DefinitionCatalog) -> Option<crate::KeywordAbilityId> {
    catalog.registries.keywords.id_for("Beam me up")
}

pub(super) fn append(
    catalog: &DefinitionCatalog,
    face_id: FaceDefId,
    report: &mut RulesTextRenderReport,
) {
    let Some(face) = catalog.face(face_id) else {
        return;
    };
    let Some(cost_id) = face.flashback_cost else {
        return;
    };
    let Some(cost) = catalog.cost(cost_id) else {
        report.errors.push(RulesTextError {
            card: face.card,
            ability: None,
            mechanic: Some("casting.flashback".to_owned()),
            kind: RulesTextErrorKind::InvalidProgramShape("registered flashback cost"),
        });
        return;
    };
    let symbols = cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol);
    let mut tokens;
    if beam_me_up_keyword(catalog).is_some_and(|keyword| face.keywords.contains(&keyword)) {
        // The keyword fixes the returned creature, so only the mana prints.
        tokens = vec![RulesTextToken::Text("Beam me up ".to_owned())];
        tokens.extend(symbols);
    } else if face.flashback_additional_costs.is_empty() {
        tokens = vec![RulesTextToken::Text("Flashback ".to_owned())];
        tokens.extend(symbols);
    } else {
        let Ok(parts) =
            super::fragments::additional_cost_tokens(catalog, &face.flashback_additional_costs)
        else {
            report.errors.push(RulesTextError {
                card: face.card,
                ability: None,
                mechanic: Some("casting.flashback".to_owned()),
                kind: RulesTextErrorKind::InvalidProgramShape("flashback cost parts"),
            });
            return;
        };
        tokens = vec![RulesTextToken::Text("Flashback\u{2014}".to_owned())];
        tokens.extend(symbols);
        if !cost.symbols.is_empty() {
            tokens.push(RulesTextToken::Text(", ".to_owned()));
        }
        tokens.extend(parts);
        tokens.push(RulesTextToken::Text(".".to_owned()));
    }
    report.blocks.push(RulesTextBlock {
        source: RulesTextBlockSource::Flashback(face_id),
        tokens,
    });
}
