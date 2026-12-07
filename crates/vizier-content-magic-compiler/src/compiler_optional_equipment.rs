//! Compile the target modifier and its bounded Equipment choice.

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        crate::EffectSpec::TargetPumpThenOptionalEquipment {
            power,
            toughness,
            subtype,
            untap,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Spell
        || spec.targets.len() != 1
        || spec.duration != Some(crate::EffectDuration::UntilEndOfTurn)
    {
        return None;
    }
    Some(
        vizier_content_magic::optional_equipment_attachment::TargetEquipmentAttachment {
            power: *power,
            toughness: *toughness,
            subtype,
            untap: *untap,
        }
        .program(),
    )
}
