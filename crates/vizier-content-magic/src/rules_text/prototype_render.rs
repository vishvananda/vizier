//! Render the inset from the canonical alternative characteristic set.
use super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextRenderReport, RulesTextToken,
};
use crate::{CardDefId, DefinitionCatalog, NumberExpr};

pub(super) fn append(
    catalog: &DefinitionCatalog,
    card: CardDefId,
    policy: ReminderPolicy,
    report: &mut RulesTextRenderReport,
) {
    let Some(face) = crate::prototype_face(catalog, card) else {
        return;
    };
    let (Some(NumberExpr::Constant(power)), Some(NumberExpr::Constant(toughness))) =
        (&face.power, &face.toughness)
    else {
        return;
    };
    let Ok(cost) = super::fragments::mana_cost_tokens(catalog, face.mana_cost) else {
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Prototype ".to_owned())];
    tokens.extend(cost);
    tokens.push(RulesTextToken::Text(format!(" — {power}/{toughness}")));
    if policy == ReminderPolicy::Standard {
        tokens.push(RulesTextToken::Text(" (You may cast this spell with different mana cost, color, and size. It keeps its abilities and types.)".to_owned()));
    }
    report.blocks.insert(
        0,
        RulesTextBlock {
            source: RulesTextBlockSource::Prototype(face.id),
            tokens,
        },
    );
}
