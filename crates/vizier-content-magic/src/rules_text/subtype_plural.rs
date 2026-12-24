//! English plural vocabulary for subtype-only group subjects.
pub(crate) fn plural(singular: &str) -> String {
    match singular {
        "Merfolk" | "Kithkin" | "Eldrazi" | "Fish" | "Plains" | "Sheep" | "Equipment" => {
            singular.to_owned()
        }
        "Mouse" => "Mice".to_owned(),
        "Elf" => "Elves".to_owned(),
        "Dwarf" => "Dwarves".to_owned(),
        "Ally" => "Allies".to_owned(),
        name => format!("{name}s"),
    }
}

pub(super) fn append(
    catalog: &crate::DefinitionCatalog,
    output: &mut super::fragments::TokenBuilder,
    token: crate::RulesTextToken,
) -> Result<(), super::token::RulesTextErrorKind> {
    let singular = token.plain_text(catalog)?;
    let plural = plural(&singular);
    // Preserve semantic tokens for regular plurals and land-type substitutions.
    if let Some(suffix) = plural.strip_prefix(&singular) {
        output.token(token);
        output.text(suffix);
    } else {
        output.text(plural);
    }
    Ok(())
}

#[cfg(test)]
#[path = "subtype_plural_tests.rs"]
pub(super) mod tests;
