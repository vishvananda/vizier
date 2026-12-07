//! Both halves share the physical card's mana cost and color (CR 710.1c).
use crate::source::NormalizedFace;

pub(super) fn share_characteristics(faces: &mut [NormalizedFace]) {
    if let [front, flipped] = faces {
        flipped.mana_symbols.clone_from(&front.mana_symbols);
        flipped.colors.clone_from(&front.colors);
        flipped.color_indicator.clone_from(&front.color_indicator);
    }
}
