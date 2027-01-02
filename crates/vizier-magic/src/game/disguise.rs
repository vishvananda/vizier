//! Disguise's only difference from morph is the face-down copiable ward ability.

pub(super) fn register_profile(
    pack: &crate::CardPack,
    rules: &mut crate::state::CharacteristicRules,
    mut values: crate::state::CopiableValues,
) {
    // A disguise card has the ward of "disguise.ward" and a card that cloaks
    // has that of "cloak.ward". A match pack can have the cards of only one,
    // while the registry names both.
    let catalog = pack.catalog();
    let Some(ward) = ["disguise.ward", "cloak.ward"]
        .into_iter()
        .filter_map(|name| catalog.registries.mechanics.id_for(name))
        .find_map(|mechanic| {
            catalog
                .abilities
                .iter()
                .find(|ability| ability.mechanic == mechanic)
        })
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
