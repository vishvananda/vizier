//! A public source copy with embalm's copiable exceptions.
use crate::{ActionContract, ProgramKind, ValueType};
pub(super) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Object, ValueType::Definition, ValueType::Player],
        allowed_program_kinds: &[ProgramKind::Resolution],
        ..crate::copy_object_contract::contract()
    }
}
