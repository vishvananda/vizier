use super::{CanonicalHasher, hash_len, hash_mana_color, hash_permanent_types};

pub(crate) fn hash_token_spec(
    hash: &mut CanonicalHasher,
    count: &crate::ResolutionNumberExpression,
    token: &crate::TokenSpec,
) {
    hash_token_entry(hash, token);
    let fixed = match count {
        crate::ResolutionNumberExpression::Constant(value) => u32::try_from(*value).ok(),
        _ => None,
    };
    hash.tag(if fixed.is_none() {
        crate::semantic_tag::objects::EFFECT_CREATE_TOKEN_WITH_QUANTITY
    } else if token.abilities.is_empty() {
        49
    } else {
        crate::semantic_tag::objects::EFFECT_CREATE_TOKEN_WITH_ABILITIES
    });
    if let Some(count) = fixed {
        hash.u32(count);
    } else {
        super::special::hash_resolution_number_expression(hash, count);
    }
    hash_token_definition(hash, token);
}

pub(crate) fn hash_token_entry(hash: &mut CanonicalHasher, token: &crate::TokenSpec) {
    match token.entry_mode {
        crate::TokenEntryMode::Standard => {}
        crate::TokenEntryMode::Tapped => hash.bytes(b"token-enters-tapped-v1"),
        crate::TokenEntryMode::TappedAttacking => hash.tag(253),
    }
}

pub(crate) fn hash_token_definition(hash: &mut CanonicalHasher, token: &crate::TokenSpec) {
    if let Some(back) = &token.transform_into {
        hash.tag(255);
        hash_token_spec(hash, &crate::ResolutionNumberExpression::Constant(1), back);
    }
    if let Some(cost) = &token.mana_cost {
        hash.bytes(b"token-printed-mana-cost-v1");
        super::types::hash_mana_cost(hash, cost);
    }
    hash.bytes(token.name.as_bytes());
    hash.bool(token.copy_target);
    hash_len(hash, token.colors.len());
    for color in &token.colors {
        hash_mana_color(hash, *color);
    }
    hash_permanent_types(hash, &token.permanent_types);
    hash_len(hash, token.subtypes.len());
    for subtype in &token.subtypes {
        hash.bytes(subtype.as_bytes());
    }
    if !token.supertypes.is_empty() {
        hash.tag(254);
        hash_len(hash, token.supertypes.len());
        for supertype in &token.supertypes {
            hash.bytes(supertype.as_bytes());
        }
    }
    hash.i64(token.power);
    hash.i64(token.toughness);
    if let Some(loyalty) = token.loyalty {
        hash.bytes(b"token-starting-loyalty-v1");
        hash.i64(loyalty);
    }
    hash_len(hash, token.keywords.len());
    for keyword in &token.keywords {
        hash.i64(keyword.runtime_tag());
    }
    if !token.abilities.is_empty() {
        hash_len(hash, token.abilities.len());
        crate::hash::hash_token_identities(hash, token);
        for ast in &token.abilities {
            crate::hash::hash_ability_ast(hash, ast);
        }
    }
    if !token.copy_changes.is_empty() {
        hash.bytes(b"token-copy-changes-v1");
        hash_len(hash, token.copy_changes.len());
        for change in &token.copy_changes {
            hash.tag(change.tag());
        }
    }
}
