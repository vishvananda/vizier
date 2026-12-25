//! Fixed base stats are part of the token's copiable values, not a layer-seven bonus.
use super::{
    EngineFault, MagicEngine, MagicEventKind, ObjectReference, PlayerId, TokenDefId,
    plan_with_copiable_values,
};
pub(super) fn plan(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    copied: (&ObjectReference, (i64, i64)),
    token_characteristics: bool,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let (copied, stats) = copied;
    let object = engine
        .rules_query()
        .reference_object(copied)
        .ok_or(EngineFault::Characteristics)?;
    let mut copiable = crate::state::copiable_values_for_object(
        object,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    if token_characteristics {
        let token = engine
            .pack
            .catalog()
            .token(definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        super::copy_characteristics::apply(&mut copiable, token);
    }
    copiable.power = Some(stats.0.into());
    copiable.toughness = Some(stats.1.into());
    plan_with_copiable_values(
        engine,
        source,
        controller,
        definition,
        1,
        (pending, None),
        (copied, copiable),
    )
}
