pub(super) fn hash_add_mana(
    hash: &mut CanonicalHasher,
    colors: &[crate::ManaColor],
    amount: u32,
    controller_mana: bool,
) {
    hash.tag(1);
    hash_len(hash, colors.len());
    for color in colors {
        hash_mana_color(hash, *color);
    }
    hash.u32(amount);
    hash.bool(controller_mana);
}
