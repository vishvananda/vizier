/// Hash the typed selection, choice and rule payload independently of card wording.
fn hash_procedure(
    hash: &mut vizier_core::CanonicalHasher,
    procedure: &crate::CapturedRuleProcedure,
) {
    // Preserve the three goad shapes already used by this batch's proofs.
    use crate::EffectDuration::{Permanent, UntilEndOfTurn};
    use vizier_rules::CapturedRuleKind::{CantBlock, Goad};
    let tag = match (
        procedure.selection,
        procedure.optional,
        procedure.rules.as_slice(),
    ) {
        (crate::CapturedRuleSelection::Target, true, [(Goad, Permanent)]) => {
            crate::semantic_tag::objects::EFFECT_MAY_GOAD_TARGET_CREATURE
        }
        (crate::CapturedRuleSelection::CreaturesNotControlled, false, [(Goad, Permanent)]) => {
            crate::semantic_tag::objects::EFFECT_GOAD_OTHER_CREATURES
        }
        (
            crate::CapturedRuleSelection::LegalTargetGroup { maximum: 3 },
            false,
            [(CantBlock, UntilEndOfTurn), (Goad, Permanent)],
        ) => crate::semantic_tag::objects::EFFECT_GOAD_AND_RESTRICT_BLOCKING,
        _ => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_APPLY_CAPTURED_RULES,
            );
            match procedure.selection {
                crate::CapturedRuleSelection::Target => hash.tag(1),
                crate::CapturedRuleSelection::LegalTargetGroup { maximum } => {
                    hash.tag(2);
                    hash.u32(u32::from(maximum));
                }
                crate::CapturedRuleSelection::CreaturesNotControlled => hash.tag(3),
            }
            hash.bool(procedure.optional);
            super::hash_len(hash, procedure.rules.len());
            for (rule, value) in &procedure.rules {
                hash.u32(u32::from(rule.tag()));
                super::hash_effect_duration(hash, Some(value.clone()));
            }
            return;
        }
    };
    crate::semantic_tag::hash_extended_tag(hash, tag);
}
