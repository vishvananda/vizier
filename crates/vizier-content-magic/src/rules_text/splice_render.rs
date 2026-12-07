use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextError, RulesTextErrorKind,
    RulesTextRenderReport, RulesTextToken, TermCase,
};
use crate::{DefinitionCatalog, FaceDefId, SpliceQualification};

pub(super) fn append(
    catalog: &DefinitionCatalog,
    face: FaceDefId,
    report: &mut RulesTextRenderReport,
) {
    let Some(definition) = catalog.face(face) else {
        return;
    };
    for splice in &definition.splice {
        let Some(cost) = catalog.cost(splice.cost) else {
            report.errors.push(RulesTextError {
                card: definition.card,
                ability: None,
                mechanic: Some("casting.splice".to_owned()),
                kind: RulesTextErrorKind::InvalidProgramShape("registered splice cost"),
            });
            continue;
        };
        let mut tokens = vec![RulesTextToken::Text("Splice onto ".to_owned())];
        match &splice.qualification {
            SpliceQualification::CardTypes(types) => {
                for (index, kind) in types.iter().enumerate() {
                    if index != 0 {
                        tokens.push(RulesTextToken::Text(" or ".to_owned()));
                    }
                    tokens.push(RulesTextToken::CardType(*kind, TermCase::Lowercase));
                }
            }
            SpliceQualification::Subtype(subtype) => {
                tokens.push(RulesTextToken::Subtype(*subtype, TermCase::Capitalized));
            }
        }
        if splice.additional_costs.is_empty() {
            tokens.push(RulesTextToken::Text(" ".to_owned()));
            tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
        } else {
            tokens.push(RulesTextToken::Text("—".to_owned()));
            match super::fragments::additional_cost_tokens(catalog, &splice.additional_costs) {
                Ok(cost) => tokens.extend(cost),
                Err(kind) => {
                    report.errors.push(RulesTextError {
                        card: definition.card,
                        ability: None,
                        mechanic: Some("casting.splice".to_owned()),
                        kind,
                    });
                    continue;
                }
            }
            tokens.push(RulesTextToken::Text(".".to_owned()));
        }
        report.blocks.push(RulesTextBlock {
            source: RulesTextBlockSource::Splice(face),
            tokens,
        });
    }
}
