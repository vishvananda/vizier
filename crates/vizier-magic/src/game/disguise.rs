//! Disguise's only difference from morph is the face-down copiable ward ability.

pub(super) fn register_profile(
    pack: &crate::CardPack,
    rules: &mut crate::state::CharacteristicRules,
    mut values: crate::state::CopiableValues,
) {
    let Some(mechanic) = pack
        .catalog()
        .registries
        .mechanics
        .id_for("disguise.ward")
        .or_else(|| pack.catalog().registries.mechanics.id_for("cloak.ward"))
    else {
        return;
    };
    let Some(ward) = pack
        .catalog()
        .abilities
        .iter()
        .find(|ability| ability.mechanic == mechanic)
    else {
        return;
    };
    values.abilities = [ward.id].into();
    rules
        .register_face_down_values(super::cloak::CLOAK_FACE_DOWN, values.clone())
        .expect("unique cloak face-down profile");
    rules
        .register_face_down_values(super::morph::DISGUISE_FACE_DOWN, values)
        .expect("unique disguise face-down profile");
}

#[cfg(test)]
#[path = "disguise_tests.rs"]
pub(crate) mod tests;
