/// Finishes a resolving ability whose own runtime owner already applied every
/// decision, so only its zone changes and shuffles remain.
pub(super) fn finish_ability_object_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    requests: Vec<ZoneChangeRequest>,
    library_edits: Vec<crate::state::LibraryEdit>,
) -> MagicOutcome {
    finish_ability_object_choice_with_draws(
        engine,
        meta,
        object,
        Vec::new(),
        requests,
        library_edits,
    )
}

pub(super) fn finish_ability_object_choice_with_draws(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    draws: Vec<super::draw::DrawInstruction>,
    requests: Vec<ZoneChangeRequest>,
    library_edits: Vec<crate::state::LibraryEdit>,
) -> MagicOutcome {
    commit_stack_ability_effects(
        engine,
        meta,
        object,
        StackEffectCommit {
            reveal_grants: Vec::new(),
            finalize: true,
            source_plan: super::payment::ManaSourcePaymentPlan::default(),
            payment_change: Vec::new(),
            mutations: Vec::new(),
            after: Vec::new(),
            damage: super::prevention::DamageResolution::Complete {
                damage: None,
                mutations: Vec::new(),
            },
            draws,
            random_discards: Vec::new(),
            requests,
            payment_zone_changes: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits,
        },
    )
}
