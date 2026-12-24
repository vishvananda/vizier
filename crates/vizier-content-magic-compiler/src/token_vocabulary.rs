//! Token definitions contribute vocabulary on both faces, including blank backs.
use crate::CompiledToken;
use std::collections::BTreeSet;

pub(crate) fn extend(
    tokens: &[CompiledToken],
    card_names: &mut BTreeSet<String>,
    card_types: &mut BTreeSet<String>,
    subtypes: &mut BTreeSet<String>,
    keywords: &mut BTreeSet<String>,
    supertypes: &mut BTreeSet<String>,
) {
    for compiled in tokens {
        let token = &compiled.spec;
        card_names.insert(token.name.clone());
        card_types.extend(
            token
                .permanent_types
                .iter()
                .map(|value| value.oracle_name().to_owned()),
        );
        supertypes.extend(token.supertypes.iter().cloned());
        subtypes.extend(token.subtypes.iter().cloned());
        keywords.extend(compiled.abilities.iter().filter_map(|ability| {
            match ability.mechanic_id.as_str() {
                "keyword.training" => Some("Training".to_owned()),
                "keyword.decayed" => Some("Decayed".to_owned()),
                "keyword.prowess" => Some("Prowess".to_owned()),
                _ => None,
            }
        }));
        keywords.extend(
            token
                .keywords
                .iter()
                .map(|value| value.oracle_name().to_owned()),
        );
    }
}
