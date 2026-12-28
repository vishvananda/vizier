//! Pure catalog & state inspection for CR 607.2a exiled-card records.

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityOwner, CardDefId, DefinitionCatalog, StaticOperation,
};
use vizier_core::ObjectId;

use crate::state::MagicState;

pub fn card_reads(catalog: &DefinitionCatalog, definition: AbilityDefId) -> bool {
    match catalog.ability(definition).map(|ability| ability.owner) {
        Some(AbilityOwner::Face(face)) => catalog
            .face(face)
            .is_some_and(|face| printed_reads(catalog, face.card)),
        Some(AbilityOwner::Token(token)) => catalog
            .token(token)
            .is_some_and(|token| abilities_read(catalog, &token.abilities)),
        None => false,
    }
}

/// The abilities of each face are printed on the card (rule 607.1b).
pub fn printed_reads(catalog: &DefinitionCatalog, card: CardDefId) -> bool {
    catalog.card(card).is_some_and(|card| {
        card.faces
            .iter()
            .filter_map(|face| catalog.face(*face))
            .any(|face| abilities_read(catalog, &face.abilities))
    })
}

pub fn abilities_read(catalog: &DefinitionCatalog, abilities: &[AbilityDefId]) -> bool {
    abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .any(|ability| ability_reads(catalog, ability) || granted_reads(catalog, ability))
}

/// A station symbol or another static part gives its object an ability that
/// the face lists only through the grant (rule 607.5).
fn granted_reads(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .static_contributions
        .iter()
        .filter_map(|part| catalog.static_operations(part.program).ok())
        .flatten()
        .any(|operation| {
            matches!(operation, StaticOperation::GrantAbility { ordinal, .. }
                if catalog
                    .ability_on_owner(ability.owner, *ordinal)
                    .and_then(|id| catalog.ability(id))
                    .is_some_and(|granted| ability_reads(catalog, granted)))
        })
}

/// Whether one ability reads the record of its object.
pub fn ability_reads(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let programs = &ability.programs;
    programs
        .condition
        .into_iter()
        .chain(programs.cost)
        .chain(programs.resolution)
        .chain(programs.replacement)
        .chain(programs.continuous.iter().copied())
        .chain(ability.static_contributions.iter().map(|part| part.program))
        .chain(
            ability
                .static_contributions
                .iter()
                .filter_map(|part| Some(part.value?.program)),
        )
        .filter_map(|program| catalog.program(program))
        .any(vizier_content_magic::reads_exile_record)
        || vizier_content_magic::targets_read_exile_record(ability)
        || ability.additional_costs.iter().any(|cost| {
            matches!(
                cost,
                vizier_content_magic::AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. }
            )
        })
        || ability.activation.as_ref().is_some_and(|activation| {
            matches!(
                activation.mana_colors_among,
                Some(vizier_content_magic::TargetPredicate::ObjectMatching {
                    domain: vizier_content_magic::TargetObjectDomain::ExiledWithSource,
                    ..
                })
            )
        })
}

/// The object, when its card reads the record. A copy has the abilities of
/// what it copied, and they read the copy's own record (rule 607.2).
pub fn reading_card(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    object: ObjectId,
) -> Option<ObjectId> {
    let card = state.objects().get(object)?.representation.card_like()?;
    let reads = if let Some(copy) = &card.copy {
        abilities_read(catalog, &copy.copiable.abilities)
    } else {
        printed_reads(catalog, card.card_definition()?)
    };
    reads.then_some(object)
}
