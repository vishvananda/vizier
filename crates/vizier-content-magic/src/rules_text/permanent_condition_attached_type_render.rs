use crate::{
    DefinitionCatalog, PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier,
};

use super::super::RulesTextErrorKind;
use super::RulesTextToken;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    condition: &PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if matches!(
        condition.quantifier,
        PermanentSetQuantifier::AttachedObjectHasColor(_)
            | PermanentSetQuantifier::AttachedObjectControllerControlsAnother(_)
    ) && (condition.negated || condition.predicate != PermanentSetPredicate::default())
    {
        return Some(Err(super::invalid()));
    }
    match condition.quantifier {
        PermanentSetQuantifier::AttachedObjectHasColor(color) => {
            return Some(Ok(vec![RulesTextToken::Text(format!(
                "it's {}",
                super::super::vocabulary::color_name(color)
            ))]));
        }
        PermanentSetQuantifier::AttachedObjectControllerControlsAnother(kind) => {
            return Some(
                catalog
                    .registries
                    .card_types
                    .get(kind)
                    .map(|kind| {
                        vec![RulesTextToken::Text(format!(
                            "its controller controls another {}",
                            kind.external_id.to_ascii_lowercase()
                        ))]
                    })
                    .ok_or_else(super::invalid),
            );
        }
        _ => {}
    }
    let PermanentSetQuantifier::AttachedObjectHasCardType(card_type) = condition.quantifier else {
        return None;
    };
    Some((|| {
        if condition.predicate != PermanentSetPredicate::default() {
            return Err(super::invalid());
        }
        let kind = catalog
            .registries
            .card_types
            .get(card_type)
            .ok_or_else(super::invalid)?;
        Ok(vec![RulesTextToken::Text(format!(
            "enchanted permanent is a {}",
            kind.external_id.to_ascii_lowercase()
        ))])
    })())
}
