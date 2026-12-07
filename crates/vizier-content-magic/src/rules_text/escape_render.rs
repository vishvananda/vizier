use super::token::{NumberStyle, NumberToken};
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextRenderReport, RulesTextToken};
use crate::{DefinitionCatalog, FaceDefId, NumberExpr};

pub(super) fn append(
    catalog: &DefinitionCatalog,
    face_id: FaceDefId,
    reminder: bool,
    report: &mut RulesTextRenderReport,
) {
    let Some(face) = catalog.face(face_id) else {
        return;
    };
    let Some(escape) = face.escape.as_ref() else {
        return;
    };
    let Some(cost) = catalog.cost(escape.cost) else {
        report.errors.push(super::RulesTextError {
            card: face.card,
            ability: None,
            mechanic: Some("casting.escape".to_owned()),
            kind: super::RulesTextErrorKind::InvalidProgramShape("registered escape cost"),
        });
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Escape—".to_owned())];
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    tokens.push(RulesTextToken::Text(", Exile ".to_owned()));
    tokens.push(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(i64::from(escape.exile_count)),
        style: NumberStyle::Word,
    }));
    tokens.push(RulesTextToken::Text(
        if escape.exile_count == 1 {
            " other card from your graveyard."
        } else {
            " other cards from your graveyard."
        }
        .to_owned(),
    ));
    if reminder {
        tokens.push(RulesTextToken::Text(
            " (You may cast this card from your graveyard for its escape cost.)".to_owned(),
        ));
    }
    report.blocks.push(RulesTextBlock {
        source: RulesTextBlockSource::Escape(face_id),
        tokens,
    });
}
