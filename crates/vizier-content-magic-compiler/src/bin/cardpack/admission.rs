//! Set admission: a card is a candidate only when it compiles and a catalog
//! linked from its set renders the card's public rules text.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{AbilityOwner, CardDefId, DefinitionCatalog};
use vizier_content_magic_compiler::{
    CardCoverage, CardPackCompileError, CardSource, CatalogError, CompiledCard, CoverageReport,
    CoverageStatus, Diagnostic, RulesTextError, RulesTextErrorKind, UnsupportedReason,
    build_catalog, link_catalog_dependencies, ruleset_for_cards, validate_rules_text_coverage,
};
use vizier_rules::Ruleset;

use super::ToolError;

pub(super) struct SetAdmission<'a> {
    pub(super) admitted: Vec<&'a CardSource>,
    pub(super) coverage: CoverageReport,
    /// The cards that an admitted card names and that a pack must hold beside
    /// it (rule 111.11), as Oracle ID and name.
    pub(super) named: BTreeMap<String, BTreeSet<(String, String)>>,
}

/// Compiles every card, links the compiled ones into one catalog and demotes
/// each card whose rules text does not render, recording every failure.
#[cfg(test)]
pub(super) fn admit_set<'a>(
    cards: &'a [CardSource],
    ruleset: &Ruleset,
) -> Result<SetAdmission<'a>, ToolError> {
    let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared()
        .map_err(|error| ToolError::OracleGrammar(error.to_string()))?;
    admit_set_with(
        cards,
        ruleset,
        |card, ruleset| grammar.compile(card, ruleset),
        &mut |name| Err(format!("missing named definition {name:?}")),
    )
}

pub(super) fn admit_set_with<'a>(
    cards: &'a [CardSource],
    ruleset: &Ruleset,
    compile: impl Fn(&CardSource, &Ruleset) -> Result<CompiledCard, Box<CardCoverage>>,
    load: &mut dyn FnMut(&str) -> Result<CompiledCard, String>,
) -> Result<SetAdmission<'a>, ToolError> {
    let mut coverage = Vec::with_capacity(cards.len());
    let mut admitted = Vec::with_capacity(cards.len());
    let mut compiled = Vec::new();
    // A card answers for itself and for each card that it names.
    let mut owners = BTreeMap::<String, BTreeSet<usize>>::new();
    let mut linked = Vec::new();
    let mut named = BTreeMap::new();
    for (index, card) in cards.iter().enumerate() {
        match compile(card, ruleset) {
            Ok(card) => {
                coverage.push(card.coverage.clone());
                let own = card.card.oracle_id.clone();
                let graph = CompiledCard::with_named_conjure_dependencies(vec![card], &mut *load);
                let mut graph = match graph {
                    Ok(graph) => graph.into_iter(),
                    Err(detail) => {
                        refuse(
                            &mut coverage[index],
                            UnsupportedReason::UnsupportedSyntax,
                            detail,
                        );
                        admitted.push(false);
                        continue;
                    }
                };
                owners.entry(own.clone()).or_default().insert(index);
                admitted.push(true);
                compiled.extend(graph.next());
                let mut dependencies = BTreeSet::new();
                for card in graph {
                    let id = card.card.oracle_id.clone();
                    owners.entry(id.clone()).or_default().insert(index);
                    dependencies.insert((id, card.card.name.clone()));
                    linked.push(card);
                }
                if !dependencies.is_empty() {
                    named.insert(own, dependencies);
                }
            }
            Err(failure) => {
                coverage.push(*failure);
                admitted.push(false);
            }
        }
    }
    let mut present = compiled
        .iter()
        .map(|card| card.card.oracle_id.clone())
        .collect::<BTreeSet<_>>();
    linked.retain(|card| present.insert(card.card.oracle_id.clone()));
    compiled.extend(linked);
    let compiled =
        link_catalog_dependencies(compiled, ruleset).map_err(CardPackCompileError::from)?;
    let set_ruleset = ruleset_for_cards(ruleset, &compiled)?;
    let catalog = build_catalog(compiled, &set_ruleset).map_err(ToolError::Catalog)?;
    let errors = validate_rules_text_coverage(&catalog)
        .err()
        .map_or_else(Vec::new, |failure| failure.errors);
    for error in &errors {
        let answering = printed_definition(&catalog, error.card)
            .and_then(|card| owners.get(card))
            .ok_or(ToolError::Catalog(CatalogError::InvalidReference))?;
        for index in answering {
            demote(&mut coverage[*index], error);
            admitted[*index] = false;
        }
    }
    Ok(SetAdmission {
        admitted: cards
            .iter()
            .zip(admitted)
            .filter_map(|(card, admitted)| admitted.then_some(card))
            .collect(),
        coverage: CoverageReport::from_cards(coverage),
        named,
    })
}

fn printed_definition(catalog: &DefinitionCatalog, id: CardDefId) -> Option<&str> {
    let definition = catalog.card(id)?;
    if !definition.oracle_id.is_empty() {
        return Some(&definition.oracle_id);
    }
    let ability = catalog
        .abilities
        .iter()
        .find(|ability| ability.emblem_definition == Some(id))?;
    let AbilityOwner::Face(face) = ability.owner else {
        return None;
    };
    catalog
        .card(catalog.face(face)?.card)
        .map(|card| card.oracle_id.as_str())
}

fn demote(coverage: &mut CardCoverage, error: &RulesTextError) {
    refuse(
        coverage,
        UnsupportedReason::UnrenderableRulesText,
        rules_text_detail(error),
    );
}

fn refuse(coverage: &mut CardCoverage, reason: UnsupportedReason, detail: String) {
    coverage.status = CoverageStatus::Unsupported;
    coverage.diagnostics.push(Diagnostic {
        reason,
        face: None,
        ability: None,
        source_start: 0,
        source_end: 0,
        detail,
    });
}

/// Names the failing mechanic, the error kind and its explanation, for
/// example `mana.add_choice_sequence: InvalidProgramShape: ability program
/// does not match mana-choice discriminator comparison`.
fn rules_text_detail(error: &RulesTextError) -> String {
    let mechanic = error
        .mechanic
        .as_deref()
        .unwrap_or(if error.ability.is_some() {
            "ability"
        } else {
            "card"
        });
    format!("{mechanic}: {}: {}", kind_name(&error.kind), error.kind)
}

/// Returns the mechanic that [`rules_text_detail`] put first.
pub(super) fn rules_text_mechanic(detail: &str) -> &str {
    detail
        .split_once(": ")
        .map_or(detail, |(mechanic, _)| mechanic)
}

const fn kind_name(kind: &RulesTextErrorKind) -> &'static str {
    match kind {
        RulesTextErrorKind::MissingCard => "MissingCard",
        RulesTextErrorKind::MissingFace => "MissingFace",
        RulesTextErrorKind::MissingAbility => "MissingAbility",
        RulesTextErrorKind::MissingMechanic => "MissingMechanic",
        RulesTextErrorKind::MissingSourceText => "MissingSourceText",
        RulesTextErrorKind::MissingSemanticToken(_) => "MissingSemanticToken",
        RulesTextErrorKind::UnsupportedMechanic => "UnsupportedMechanic",
        RulesTextErrorKind::InvalidProgramShape(_) => "InvalidProgramShape",
    }
}
