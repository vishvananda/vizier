//! Resolution of a cost-only spell has no effects; payment belongs to announcement.
pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    if spec.kind != crate::AbilityKind::Spell
        || !spec.effects.is_empty()
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || !matches!(
            spec.additional_costs.as_slice(),
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::CollectEvidence(_)
                    | crate::AdditionalCostExtension::Flash(_)
                    | crate::AdditionalCostExtension::Behold { .. }
                    | crate::AdditionalCostExtension::ReturnPermanentsToHand { .. }
                    | crate::AdditionalCostExtension::ExileCardsFromYourGraveyard { .. }
                    | crate::AdditionalCostExtension::Waterbend(_)
            )]
        )
    {
        return None;
    }
    Some(vizier_rules::Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![vizier_rules::Operation::Return],
    })
}
