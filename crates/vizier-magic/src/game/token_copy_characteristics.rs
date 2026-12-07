//! Copiable token exceptions retain names, abilities, supertypes and card types.
use crate::state::CopiableValues;
use vizier_content_magic::TokenDefinition;

pub(super) fn apply(values: &mut CopiableValues, token: &TokenDefinition) {
    values.colors = token.colors;
    values.mana_cost = None;
    for subtype in &token.type_line.subtypes {
        if !values.type_line.subtypes.contains(subtype) {
            values.type_line.subtypes.push(*subtype);
        }
    }
    values.type_line.subtypes.sort();
}
