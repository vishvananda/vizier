use super::{CanonicalHasher, ProgramKind, Register, hash_len, hash_value_type};
pub fn hash_registers(hash: &mut CanonicalHasher, values: &[Register]) {
    hash_len(hash, values.len());
    for value in values {
        hash_register(hash, *value);
    }
}

pub fn hash_register(hash: &mut CanonicalHasher, value: Register) {
    hash.u32(u32::from(value.index));
    hash_value_type(hash, value.value_type);
}

pub fn hash_option_register(hash: &mut CanonicalHasher, value: Option<Register>) {
    match value {
        Some(value) => {
            hash.tag(1);
            hash_register(hash, value);
        }
        None => hash.tag(0),
    }
}

pub fn hash_program_kind(hash: &mut CanonicalHasher, value: ProgramKind) {
    hash.tag(match value {
        ProgramKind::Resolution => 1,
        ProgramKind::ActivatedCost => 2,
        ProgramKind::TriggerCondition => 3,
        ProgramKind::TriggerResolution => 4,
        ProgramKind::Replacement => 5,
        ProgramKind::ContinuousContribution => 6,
        ProgramKind::StateBasedAction => 7,
        ProgramKind::ProjectionContribution => 8,
        ProgramKind::TriggerEventCondition => 9,
    });
}
