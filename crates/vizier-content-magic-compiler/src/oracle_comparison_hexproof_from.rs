//! Qualified keyword separators use the same typed recognizer as compilation.
fn has_family(keywords: &[String]) -> bool {
    keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Hexproof from"))
}

pub(super) fn is_keyword_part(part: &str, keywords: &[String]) -> bool {
    has_family(keywords) && crate::compiler_hexproof_from::parse(part).is_some()
}

pub(super) fn parts(line: &str, keywords: &[String]) -> Vec<String> {
    line.split([',', ';'])
        .map(str::trim)
        .flat_map(|part| {
            if has_family(keywords)
                && let Some(qualities) = crate::compiler_hexproof_from::parse(part)
            {
                qualities
                    .into_iter()
                    .map(|quality| quality.oracle_name().to_owned())
                    .collect()
            } else {
                vec![part.to_owned()]
            }
        })
        .collect()
}
