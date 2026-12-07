//! Sentence boundaries for a bounded sequence of independently parsed instructions.

/// Keep exact byte spans. `protected` returns how many leading bytes of a
/// sentence cannot end it (a source name with a period in it); the game owns
/// that phrase. Callers must recognize every returned sentence before admitting
/// the sequence.
/// # Errors
/// Returns the unconsumed span for missing punctuation, empty input or too many
/// instructions. No successful prefix is returned on failure.
pub fn sentences(
    text: &str,
    protected: impl Fn(&str) -> usize,
    maximum: usize,
) -> Result<Vec<(usize, &str)>, std::ops::Range<usize>> {
    let mut result = Vec::new();
    let mut offset = 0;
    while offset < text.len() {
        let rest = text[offset..].trim_start();
        offset = text.len() - rest.len();
        if rest.is_empty() {
            break;
        }
        if result.len() == maximum {
            return Err(offset..text.len());
        }
        let protected = protected(rest);
        let end = rest
            .match_indices('.')
            .find(|(index, _)| {
                *index >= protected
                    && rest[index + 1..]
                        .chars()
                        .next()
                        .is_none_or(char::is_whitespace)
            })
            .map(|(index, _)| index + 1)
            .ok_or(offset..text.len())?;
        result.push((offset, &rest[..end]));
        offset += end;
    }
    if result.is_empty() {
        return Err(0..text.len());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn instructions_keep_spans_protect_names_and_refuse_incomplete_or_excess_text() {
        let text = "  Draw two cards.\nÉlan. Echo deals 2 damage to any target.  You gain 3 life. ";
        let name = |rest: &str| {
            if rest.starts_with("Élan. Echo deals ") {
                "Élan. Echo".len()
            } else {
                0
            }
        };
        let parts = sentences(text, name, 3).unwrap();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1].1, "Élan. Echo deals 2 damage to any target.");
        for (start, part) in parts {
            assert_eq!(&text[start..start + part.len()], part);
        }
        assert_eq!(sentences("Draw a card. Unknown", |_| 0, 8), Err(13..20));
        assert_eq!(
            sentences("Draw a card. Draw a card.", |_| 0, 1),
            Err(13..25)
        );
        assert!(sentences(" ", |_| 0, 8).is_err());
        assert_eq!(sentences("You gain 1.5 life.", |_| 0, 8).unwrap().len(), 1);
    }
}
