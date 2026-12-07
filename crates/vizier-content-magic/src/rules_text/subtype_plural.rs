//! English plural vocabulary for subtype-only group subjects.
pub(crate) fn plural(singular: &str) -> String {
    match singular {
        "Mouse" => "Mice".to_owned(),
        "Elf" => "Elves".to_owned(),
        "Dwarf" => "Dwarves".to_owned(),
        "Ally" => "Allies".to_owned(),
        name => format!("{name}s"),
    }
}

#[cfg(test)]
#[path = "subtype_plural_tests.rs"]
pub(super) mod tests;
