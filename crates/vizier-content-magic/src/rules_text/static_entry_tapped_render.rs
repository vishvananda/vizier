use super::super::token::{RulesTextToken, TermCase};
use crate::{AbilitySource, DefinitionCatalog};

pub(super) fn render(catalog: &DefinitionCatalog, face: AbilitySource<'_>) -> Vec<RulesTextToken> {
    // For a permanent that is both an artifact and a land, the entry
    // replacement names the land type, as printed on artifact lands.
    if let Some(land) = catalog.registries.card_types.id_for("Land")
        && face.type_line.card_types.contains(&land)
    {
        return vec![
            RulesTextToken::Text("This ".to_owned()),
            RulesTextToken::CardType(land, TermCase::Lowercase),
            RulesTextToken::Text(" enters tapped.".to_owned()),
        ];
    }
    super::render_source_rule(catalog, face, " enters tapped.")
}

pub(super) fn render_permanent_threshold(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    threshold: crate::EntryPermanentThreshold,
) -> Vec<RulesTextToken> {
    use super::super::fragments::{TokenBuilder, number, object_subject};
    use super::super::token::NumberStyle;

    let singular =
        threshold.bound.is_minimum() && threshold.bound.count() == 1 && !threshold.exclude_source;
    let noun = threshold.card_type.oracle_name().to_ascii_lowercase();
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" enters tapped unless you control ");
    if singular {
        let article = if noun.starts_with(['a', 'e']) && !threshold.basic_only {
            "an "
        } else {
            "a "
        };
        output.text(article);
    } else {
        output.token(number(
            i64::from(threshold.bound.count()),
            NumberStyle::Word,
        ));
        output.text(if threshold.bound.is_minimum() {
            " or more "
        } else {
            " or fewer "
        });
    }
    if threshold.exclude_source {
        output.text("other ");
    }
    if threshold.basic_only {
        output.text("basic ");
    }
    output.text(&noun);
    if !singular {
        output.text("s");
    }
    output.text(".");
    output.finish()
}
