//! One typed owner for gaining the activated abilities of a card collection.
use vizier_rules::{ContributionKind, Operation, Program, ProgramKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    AllGraveyardCreatures,
    LinkedExile,
    CraftedExileOnceEachTurn,
}

pub(super) fn lower_effect(effect: &crate::EffectSpec) -> Option<Program> {
    let source = match effect {
        crate::EffectSpec::ActivatedAbilitiesFromCards(source) => *source,
        _ => return None,
    };
    Some(program(source))
}

pub(super) fn program(source: Source) -> Program {
    let kind = match source {
        Source::AllGraveyardCreatures => ContributionKind::GrantActivatedAbilitiesFromAllGraveyards,
        Source::LinkedExile => ContributionKind::GrantActivatedAbilitiesFromLinkedExile,
        Source::CraftedExileOnceEachTurn => {
            ContributionKind::GrantActivatedAbilitiesFromCraftedExile
        }
    };
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

pub(super) fn hash_linked_exile(hash: &mut vizier_core::CanonicalHasher) {
    use crate::semantic_tag::continuous;
    crate::semantic_tag::hash_extended_tag(
        hash,
        continuous::EFFECT_STATIC_ACTIVATED_ABILITIES_FROM_LINKED_EXILE,
    );
}
