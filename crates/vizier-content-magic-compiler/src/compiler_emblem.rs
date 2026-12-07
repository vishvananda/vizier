//! Compile a created emblem's embedded powers as an ordinary command-zone face.

use std::collections::BTreeSet;

use vizier_content_magic::{CatalogError, LocalCardId, card_identity};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, Register, Ruleset, ValueType,
};

use crate::{
    AbilityAst, AbilityKind, AbilitySpec, CardCompilerInput, CatalogCompilationError, CompiledCard,
    EffectSpec, NormalizedCard, StructuredAbility, TargetSpecPredicate,
};

pub(super) fn template_identity(
    source: &NormalizedCard,
    face: u32,
    ordinal: u32,
) -> Option<LocalCardId> {
    Some(vizier_content_magic::embedded_emblem_identity(
        card_identity(&source.oracle_id, source.local_id.as_ref())?,
        face,
        ordinal,
    ))
}

pub(super) fn abilities(spec: &AbilitySpec) -> Option<&[AbilityAst]> {
    let [EffectSpec::EmblemCreation { abilities }] = spec.effects.as_slice() else {
        return None;
    };
    Some(abilities)
}

pub(super) fn with_dependencies(
    mut cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledCard>, CatalogCompilationError> {
    let mut templates = Vec::new();
    let mut supplied: BTreeSet<_> = cards
        .iter()
        .filter_map(|card| {
            (card.card.layout == crate::Layout::Emblem)
                .then_some(card.card.local_id.as_ref())
                .flatten()
                .cloned()
        })
        .collect();
    for creator in &cards {
        for ability in creator.all_abilities() {
            let Some(embedded) = abilities(&ability.spec) else {
                continue;
            };
            let identity = template_identity(&creator.card, ability.face_index, ability.ordinal)
                .ok_or(CatalogCompilationError::Catalog(
                    CatalogError::InvalidReference,
                ))?;
            if !supplied.insert(identity.clone()) {
                continue;
            }
            let source = serde_json::from_value(serde_json::json!({
                "local_id": identity,
                "name": format!("{} Emblem", creator.card.name),
                "layout": "emblem",
                "type_line": "",
            }))
            .map_err(|_| CatalogCompilationError::Catalog(CatalogError::InvalidReference))?;
            let abilities = embedded
                .iter()
                .zip(0..)
                .map(|(ast, ordinal)| StructuredAbility {
                    face_index: 0,
                    ordinal,
                    ast: ast.clone(),
                })
                .collect();
            templates.push(
                CardCompilerInput::Structured { source, abilities }
                    .compile(ruleset)
                    .map_err(CatalogCompilationError::Compilation)?,
            );
        }
    }
    cards.extend(templates);
    Ok(cards)
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let embedded = abilities(spec)?;
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if embedded.is_empty()
        || spec.kind != AbilityKind::Activated
        || target.minimum != 1
        || target.maximum != 1
        || target.predicate != TargetSpecPredicate::OpponentPlayer
    {
        return None;
    }
    let target = Register::new(0, ValueType::Player);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::EmblemCreation),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::EmblemCreation,
                inputs: vec![target, ability],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
