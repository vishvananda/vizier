pub(super) fn set_tapped_requires_legal_target_group(
    chosen_x_targets: bool,
    target_maximum: Option<u16>,
) -> bool {
    chosen_x_targets || target_maximum.is_some_and(|maximum| maximum > 1)
}
