use vizier_content_magic::Layout;

use crate::source::NormalizedCard;

/// A split layout is one card with two independently printed halves.
pub(crate) fn has_two_halves(card: &NormalizedCard) -> bool {
    if card.layout != Layout::Split {
        return false;
    }
    let [left, right] = card.faces.as_slice() else {
        return false;
    };
    card.name
        .split_once(" // ")
        .is_some_and(|(first, second)| first == left.name && second == right.name)
}
