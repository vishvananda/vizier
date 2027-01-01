//! Fixed base stats are part of the token's copiable values, not a layer-seven bonus.
use super::{
    CopiedValues, EngineFault, MagicEngine, MagicEventKind, ObjectReference, PlayerId, TokenDefId,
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
    let mut values = CopiedValues::of(engine, object)?;
    let token = token_characteristics
        .then(|| {
            engine
                .pack
                .catalog()
                .token(definition)
                .ok_or(EngineFault::AbilityDefinition)
        })
        .transpose()?;
    values.change_each_face(|copiable| {
        if let Some(token) = token {
            super::copy_characteristics::apply(copiable, token);
        }
        copiable.power = Some(stats.0.into());
        copiable.toughness = Some(stats.1.into());
        Ok(())
    })?;
    plan_with_copiable_values(
        engine,
        source,
        controller,
        definition,
        1,
        (pending, None),
        (copied, values, None),
    )
}
