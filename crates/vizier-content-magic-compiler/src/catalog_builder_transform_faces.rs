use crate::{CompiledCard, Layout};

/// Source metadata lists keywords for the whole printing. Each face of a
/// transform, modal double-faced or Adventure card receives only its printed keywords,
/// in that face's Oracle order. Printing-wide metadata keeps its own order.
pub(super) fn keywords(compiled: &CompiledCard, face_index: usize) -> Vec<String> {
    let card = &compiled.card;
    let face_specific = matches!(
        card.layout,
        Layout::Flip | Layout::Transform | Layout::ModalDfc | Layout::Adventure
    );
    let position = |keyword: &str| {
        #[cfg(feature = "oracle-grammar")]
        if compiled.uses_oracle_grammar() {
            return crate::compiler::keyword_presentation::bare_position(
                compiled, face_index, keyword,
            );
        }
        let _ = keyword;
        None
    };
    let mut keywords = card
        .keywords
        .iter()
        .filter_map(|keyword| {
            if card.faces.len() > 1 && keyword.as_str() == "Devoid" {
                return compiled
                    .face_declares_devoid(face_index)
                    .then(|| (keyword, position(keyword)));
            }
            if ["Transform", "Meld", "Convert"]
                .iter()
                .any(|name| keyword.eq_ignore_ascii_case(name))
                || (crate::compiler_static::parse_granted_keyword(&keyword.to_ascii_lowercase())
                    .is_some()
                    && !compiled.has_intrinsic_keyword(face_index, keyword))
            {
                return None;
            }
            let requires_position = face_specific
                || (card.layout == Layout::Split
                    && matches!(keyword.as_str(), "Aftermath" | "Jump-start"));
            if requires_position {
                Some((keyword, Some(position(keyword)?)))
            } else {
                Some((keyword, None))
            }
        })
        .collect::<Vec<_>>();
    if face_specific {
        keywords.sort_by_key(|(_, position)| *position);
    }
    keywords
        .into_iter()
        .map(|(keyword, _)| keyword.clone())
        .collect()
}
