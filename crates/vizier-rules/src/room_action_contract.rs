use super::{ActionContract, ValueType};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[
            ValueType::Target,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Player,
        ],
        ..super::effect_action_contract::status_change()
    }
}
