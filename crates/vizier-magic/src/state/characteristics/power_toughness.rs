use super::GameInt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerToughnessDelta {
    pub power: GameInt,
    pub toughness: GameInt,
}

/// CR 208.3: type-changing effects do not leave power/toughness on a
/// noncreature. Run after all layers, so later animation can still use the
/// printed values while computing the final creature's characteristics.
pub(super) fn finish(
    catalog: &vizier_content_magic::DefinitionCatalog,
    current: &mut super::CurrentCharacteristics,
) {
    let creature = catalog
        .registries
        .card_types
        .id_for(vizier_content_magic::PermanentType::Creature.oracle_name());
    if !creature.is_some_and(|kind| current.type_line.card_types.contains(&kind)) {
        current.power = None;
        current.toughness = None;
    }
}
