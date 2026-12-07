use crate::{decode_static_operations, decode_static_restriction};
use vizier_rules::Program;

pub(crate) fn valid_program(program: &Program) -> bool {
    decode_static_operations(program).is_ok() || decode_static_restriction(program).is_ok()
}
