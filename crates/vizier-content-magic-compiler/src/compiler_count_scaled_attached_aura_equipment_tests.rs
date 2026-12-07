use crate::{AbilityAst, CharacteristicCount, EffectPrimitive, EffectSpec};
use vizier_content_text::effect::CountBasis;

pub(super) fn counts_auras_and_equipment_on_the_enchanted_creature() {
    let compiled = crate::compiler_aura::compile_attached_fixture(
        "creature",
        "Enchanted creature gets +2/+2 for each Aura and Equipment attached to it.",
    );
    assert_eq!(compiled.syntax_form, "static.attached_aura_equipment_count");
    assert_eq!(
        compiled.mechanic_id,
        "continuous.attached_aura_equipment_count"
    );
    let AbilityAst::StaticEffects { effects, .. } = &compiled.ast else {
        panic!("static effects");
    };
    let [EffectSpec::Primitive(EffectPrimitive::ScaleCharacteristics { changes, count, .. })] =
        effects.as_slice()
    else {
        panic!("scaled attached effect");
    };
    assert_eq!(changes.values, [2, 2]);
    assert_eq!(
        *count,
        CountBasis::SubjectMeasure(CharacteristicCount::AttachedAurasAndEquipment)
    );
}
