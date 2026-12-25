use super::GameInt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerToughnessDelta {
    pub power: GameInt,
    pub toughness: GameInt,
}

/// The power and the toughness at one point of the layers.
pub(super) type Values = (Option<GameInt>, Option<GameInt>);

/// Keep the base numbers of rule 208.4b where a later change made the final
/// ones differ. Run after [`finish`].
pub(super) fn record_base(current: &mut super::CurrentCharacteristics, base: Option<Values>) {
    let Some((power, toughness)) = base else {
        return;
    };
    if current.power.is_some() && (current.power, current.toughness) != (power, toughness) {
        current.base = Some((
            power.unwrap_or(GameInt::ZERO),
            toughness.unwrap_or(GameInt::ZERO),
        ));
    }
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
