fn hash_command_origin(hash: &mut CanonicalHasher, origin: CommandOrigin) {
    match origin {
        CommandOrigin::Player => hash.tag(1),
        CommandOrigin::System => hash.tag(2),
        CommandOrigin::PriorityPolicy {
            profile_revision,
            yield_id,
        } => {
            hash.tag(3);
            hash.u64(profile_revision);
            if let Some(value) = yield_id {
                hash.tag(1);
                hash.u64(value);
            } else {
                hash.tag(0);
            }
        }
    }
}

impl InFlightStage {
    fn tag(&self) -> u8 {
        // Retired tag 7 belongs to the pre-v43 basic-land-type entry cursor.
        match self {
            Self::EntryValues(progress) => u8::try_from(progress.chosen.len())
                .ok()
                .filter(|ordinal| *ordinal < 16)
                .map_or(255, |ordinal| 32 + ordinal),
            Self::Variables { .. } => 1,
            Self::Targets { .. } => 2,
            Self::Payment(_) => 3,
            Self::ObjectChoice { .. } => 4,
            Self::ValueChoice { .. } => 17,
            Self::CoinFlipDecision { .. } => 18,
            Self::Modes { .. } => 5,
            Self::TapStateChoice { .. } => 6,
            Self::PlayerChoice { .. } => 8,
            Self::DamageOrder { .. } => 9,
            Self::ManaAbilityChoice { .. } => 10,
            Self::ReplacementChoice { .. } => 11,
            Self::ObjectGroupChoice { .. } => 12,
            Self::ProliferateChoice { .. } => 19,
            Self::VentureChoice { .. } => 20,
            Self::DiscardPlacementChoice { .. } => 13,
            Self::TextWordChoice { .. } => 14,
            Self::ComponentChoice { .. } => 15,
            Self::TriggerOrder { .. } => 16,
        }
    }
}

fn hash_variables(hash: &mut CanonicalHasher, variables: &[PendingVariable]) {
    hash.u64(variables.len().try_into().expect("variable count"));
    for variable in variables {
        hash.u32(variable.id.0);
        hash.i64(variable.minimum.get());
        hash.i64(variable.maximum.get());
        hash.u64(
            variable
                .allowed_values
                .len()
                .try_into()
                .expect("variable domain size"),
        );
        for value in &variable.allowed_values {
            hash.i64(value.get());
        }
    }
}
