//! Compile a created emblem's embedded powers as an ordinary command-zone face.

use std::collections::BTreeSet;

use vizier_content_magic::{
    CardCoverage, CatalogError, CoverageStatus, Diagnostic, LocalCardId, UnsupportedReason,
    card_identity,
};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, Register, Ruleset, ValueType,
};

use crate::{
    AbilityAst, AbilityKind, AbilitySpec, CardCompilerInput, CatalogCompilationError, CompiledCard,
    EffectSpec, NormalizedCard, StructuredAbility, TargetSpecPredicate,
};

pub(crate) type Definitions = std::collections::BTreeMap<(u32, u32), Vec<crate::CompiledAbility>>;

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

/// The Ring emblem of a catalog that can tempt a player (rule 701.54c).
/// One template serves every card, and an extended catalog keeps the one of
/// its parent.
fn ring_template(
    cards: &[CompiledCard],
    ruleset: &Ruleset,
    parent: Option<&vizier_content_magic::DefinitionCatalog>,
) -> Result<Option<CompiledCard>, CatalogCompilationError> {
    let tempts = Capability::CoreAction(ActionKind::RingTemptation);
    let identity = vizier_content_magic::ring_emblem_identity();
    if !cards
        .iter()
        .any(|card| card.coverage.required_capabilities.contains(&tempts))
        || parent.is_some_and(|catalog| catalog.id_for_local(&identity).is_some())
        || cards
            .iter()
            .any(|card| card.card.local_id.as_ref() == Some(&identity))
    {
        return Ok(None);
    }
    let invalid = || CatalogCompilationError::Catalog(CatalogError::InvalidReference);
    let source = serde_json::from_value(serde_json::json!({
        "local_id": identity,
        "name": "The Ring",
        "layout": "emblem",
        "type_line": "",
    }))
    .map_err(|_| invalid())?;
    let abilities = crate::oracle_node::ring_emblem::abilities(ruleset)
        .map_err(|message| CatalogCompilationError::Compilation(Box::new(unlowered(message))))?;
    crate::compiler::compile_emblem_template(source, abilities, ruleset)
        .map(Some)
        .map_err(CatalogCompilationError::Compilation)
}

/// The report of a Ring emblem whose abilities do not lower.
fn unlowered(message: String) -> CardCoverage {
    CardCoverage {
        oracle_id: String::new(),
        local_id: Some(vizier_content_magic::ring_emblem_identity()),
        layout: crate::Layout::Emblem,
        status: CoverageStatus::Unsupported,
        syntax_forms: BTreeSet::new(),
        mechanic_ids: BTreeSet::new(),
        required_capabilities: BTreeSet::new(),
        diagnostics: vec![Diagnostic {
            reason: UnsupportedReason::InvalidIr,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 0,
            detail: message,
        }],
    }
}

pub(super) fn with_dependencies(
    mut cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
    parent: Option<&vizier_content_magic::DefinitionCatalog>,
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
            let node = creator.emblems.get(&(ability.face_index, ability.ordinal));
            let legacy = abilities(&ability.spec);
            if node.is_none() && legacy.is_none() {
                continue;
            }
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
            if let Some(programs) = node {
                templates.push(
                    crate::compiler::compile_emblem_template(source, programs.clone(), ruleset)
                        .map_err(CatalogCompilationError::Compilation)?,
                );
                continue;
            }
            let abilities = legacy
                .expect("checked embedded abilities")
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
    if let Some(ring) = ring_template(&cards, ruleset, parent)? {
        cards.push(ring);
    }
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
    Some(program())
}

/// The ability controller creates the emblem and announces nothing.
pub(crate) fn controller_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::EmblemCreation)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::EmblemCreation,
                inputs: vec![controller, ability],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn program() -> Program {
    let target = Register::new(0, ValueType::Player);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    Program {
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
    }
}
