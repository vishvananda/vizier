//! Retain full or shortened self-reference wording when the object's name changes.
use super::{RulesTextBlock, RulesTextToken};
use crate::CardNameId;

pub(super) fn rewrite_self_reference(token: &mut RulesTextToken, effective_name: CardNameId) {
    match token {
        RulesTextToken::CardName(name) | RulesTextToken::ShortCardName(name) => {
            *name = effective_name;
        }
        _ => {}
    }
}

pub(super) fn rewrite_face_blocks(blocks: &mut [RulesTextBlock], effective_name: CardNameId) {
    for block in blocks {
        for token in &mut block.tokens {
            rewrite_self_reference(token, effective_name);
        }
    }
}
