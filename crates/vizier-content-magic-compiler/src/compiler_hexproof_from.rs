//! Qualified hexproof is a keyword, never unqualified hexproof metadata.
use vizier_content_magic::HexproofFromQuality;

pub(crate) fn parse(clause: &str) -> Option<Vec<HexproofFromQuality>> {
    let lower = clause.trim_end_matches('.').to_ascii_lowercase();
    let mut cursor = crate::compiler_clause_parts::ClauseCursor::new(&lower);
    cursor.take("hexproof from ").then_some(())?;
    cursor
        .take_remaining()
        .split(" and from ")
        .map(|word| {
            HexproofFromQuality::ALL.into_iter().find(|quality| {
                quality
                    .oracle_name()
                    .eq_ignore_ascii_case(&format!("Hexproof from {word}"))
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "compiler_hexproof_from_tests.rs"]
pub(crate) mod tests;
