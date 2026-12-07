use crate::{
    DefinitionCatalog, GrantedKeyword, StaticOperation, TokenDefinition, decode_static_operations,
};

use super::super::fragments::TokenBuilder;
use super::super::token::RulesTextToken;

pub(super) fn has_bands_with_other_ability(
    catalog: &DefinitionCatalog,
    token: &TokenDefinition,
) -> bool {
    token.abilities.iter().copied().any(|ability_id| {
        let Some(ability) = catalog.ability(ability_id) else {
            return false;
        };
        ability
            .static_contributions
            .iter()
            .map(|contribution| contribution.program)
            .chain(ability.programs.continuous.iter().copied())
            .filter_map(|program| catalog.program(program))
            .filter_map(|program| decode_static_operations(program).ok())
            .flatten()
            .any(|operation| {
                matches!(
                    operation,
                    StaticOperation::ModifyPowerToughness {
                        keyword: Some(GrantedKeyword::BandsWithOther),
                        ..
                    }
                )
            })
    })
}

pub(super) fn has_default_name(catalog: &DefinitionCatalog, token: &TokenDefinition) -> bool {
    let mut words = token
        .type_line
        .subtypes
        .iter()
        .filter_map(|id| {
            catalog
                .registries
                .subtypes
                .get(*id)
                .map(|entry| entry.external_id.as_str())
        })
        .collect::<Vec<_>>();
    words.push("Token");
    catalog
        .registries
        .card_names
        .get(token.name)
        .is_some_and(|name| name.external_id == words.join(" "))
}

pub(super) fn append_reminder(output: &mut TokenBuilder, name: crate::CardNameId) {
    output.text(" (Any creatures named ");
    output.token(RulesTextToken::LiteralCardName(name));
    output.text(
        " can attack in a band as long as at least one has \"bands with other creatures named ",
    );
    output.token(RulesTextToken::LiteralCardName(name));
    output.text(".\" Bands are blocked as a group. If at least two creatures named ");
    output.token(RulesTextToken::LiteralCardName(name));
    output.text(" you control, one of which has \"bands with other creatures named ");
    output.token(RulesTextToken::LiteralCardName(name));
    output.text(",\" are blocking or being blocked by the same creature, you divide that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.)");
}
