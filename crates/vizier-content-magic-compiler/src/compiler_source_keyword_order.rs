use crate::CompiledCard;

const UNLOCATED_ORDINAL: u32 = u32::MAX;

pub(super) fn ordinals(compiled: &CompiledCard, face: usize, keywords: &[String]) -> Vec<u32> {
    #[cfg(feature = "oracle-grammar")]
    if compiled.uses_oracle_grammar() {
        return keywords
            .iter()
            .map(|keyword| {
                crate::compiler::keyword_presentation::ordinal(compiled, face, keyword, |clause| {
                    clause_owns_keyword(clause, keywords, keyword)
                })
                .unwrap_or(UNLOCATED_ORDINAL)
            })
            .collect();
    }
    let _ = (compiled, face);
    vec![UNLOCATED_ORDINAL; keywords.len()]
}

#[cfg(feature = "oracle-grammar")]
fn clause_owns_keyword(clause: &str, keywords: &[String], keyword: &str) -> bool {
    let first = clause.split([',', ';']).next().unwrap_or(clause).trim();
    keywords
        .iter()
        .any(|candidate| keyword_prefix(first, candidate))
        && clause
            .split([',', ';'])
            .any(|part| keyword_prefix(part.trim(), keyword))
}

#[cfg(feature = "oracle-grammar")]
fn keyword_prefix(part: &str, keyword: &str) -> bool {
    let part = part.trim().trim_end_matches('.');
    let Some((name, suffix)) = part.split_at_checked(keyword.len()) else {
        return false;
    };
    if !name.eq_ignore_ascii_case(keyword) {
        return false;
    }
    if suffix.is_empty() {
        return true;
    }
    // These two printed forms share positions with adjacent keyword flags.
    // The bound programs already carry the verified parameters.
    if (keyword.eq_ignore_ascii_case("Ward") && suffix.starts_with(" {"))
        || (keyword.eq_ignore_ascii_case("Annihilator")
            && suffix.starts_with(' ')
            && suffix
                .trim_start()
                .starts_with(|character: char| character.is_ascii_digit()))
    {
        return true;
    }
    // Numeric and mana parameters belong to typed keyword abilities; their
    // established renderer owns placement rather than the intrinsic list.
    if suffix
        .trim_start()
        .starts_with(|character: char| character.is_ascii_digit() || character == '{')
    {
        return false;
    }
    suffix
        .starts_with(|separator: char| separator.is_whitespace() || matches!(separator, '(' | ':'))
}
