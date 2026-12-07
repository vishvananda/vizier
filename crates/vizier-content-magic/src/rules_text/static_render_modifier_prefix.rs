#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ConditionPosition {
    Leading,
    Trailing,
}

pub(super) fn condition_position(mechanic: Option<&str>) -> ConditionPosition {
    if matches!(
        mechanic,
        Some(
            "continuous.conditional_static_modifier_leading"
                | "continuous.conditional_static_modifier_leading_all_color"
                | "continuous.threshold_static_modifier_leading"
                | "continuous.threshold_static_modifier_leading_all_color"
                | "continuous.metalcraft"
                | "continuous.fateful_hour"
                | "continuous.controller_life_leading"
        )
    ) {
        ConditionPosition::Leading
    } else {
        ConditionPosition::Trailing
    }
}
