//! Magic compatibility entry points over the shared structural program hasher.
use super::{CanonicalHasher, NumberExpr, NumberVariable, Operation, Program};
#[path = "hash_program_number.rs"]
mod number;
pub use number::hash_number;
pub use vizier_rules::program_hash::{
    hash_action_kind, hash_capability, hash_capture_kind, hash_contribution_kind,
    hash_decision_kind, hash_duration_condition, hash_duration_kind, hash_duration_player,
    hash_duration_step, hash_iteration_authority, hash_option_register, hash_program_kind,
    hash_proposal_kind, hash_query_kind, hash_region_kind, hash_register, hash_registers,
    hash_restriction_kind, hash_schedule_boundary_kind, hash_selector_kind, hash_value_type,
};
pub fn hash_programs<'a>(
    hash: &mut CanonicalHasher,
    programs: impl IntoIterator<Item = &'a Program, IntoIter: ExactSizeIterator>,
) {
    vizier_rules::program_hash::hash_programs(hash, programs);
}
pub fn hash_operations(hash: &mut CanonicalHasher, operations: &[Operation]) {
    vizier_rules::program_hash::hash_operations(hash, operations);
}
pub fn hash_operation(hash: &mut CanonicalHasher, operation: &Operation) {
    vizier_rules::program_hash::hash_operation(hash, operation);
}
pub fn hash_rule_operand(hash: &mut CanonicalHasher, operation: &Operation) {
    vizier_rules::program_hash::hash_rule_operand(hash, operation);
}
