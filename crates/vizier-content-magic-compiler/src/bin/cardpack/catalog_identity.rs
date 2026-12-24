//! Compare a published Oracle Grammar build with the retained base catalog.
//!
//! A text-form migration moves clauses from a legacy recognizer onto the shared selector grammar, or deletes a
//! recognizer a general form subsumes. It may change which syntax form read a clause, so the evidence it drafts
//! and the artifact's evidence, registry and compiler hashes all change; it must not change a single compiled
//! definition. The artifact manifest's catalog hash covers exactly those definitions, so this compiles SOURCE
//! with freshly drafted evidence and compares that hash with BASE's. When they differ it names the cards whose
//! definition, faces or abilities differ, after the semantic registry entries one adds or drops: a clause read as
//! a new subtype or keyword renumbers every card that names one. The drafted evidence stays beside OUTPUT (`.evidence`), so the caller can
//! read which syntax forms now read each clause. BASE is an artifact or a release directory with its ledger.

use std::ffi::OsString;
use std::{fs, path::Path};

use serde::Serialize;
use vizier_content_magic::content_parts::load_pack;
use vizier_content_magic_compiler::{IdLedger, load_cardpack};

use super::oracle_grammar::{LEDGER_FILE, draft_published_artifact, draft_published_release};
use super::{ToolError, format_hash, path_argument, require_end};

const LISTED: usize = 24;

#[derive(Serialize)]
struct Identity {
    identical: bool,
    base_catalog_hash: String,
    candidate_catalog_hash: String,
    cards: usize,
    registry_changes: Vec<String>,
    differing_cards: Vec<String>,
}

pub(super) fn command(
    arguments: &mut impl Iterator<Item = OsString>,
    archive: &Path,
) -> Result<(), ToolError> {
    let base = path_argument(arguments.next())?;
    let source = path_argument(arguments.next())?;
    let output = path_argument(arguments.next())?;
    require_end(arguments)?;
    let base_path = base;
    let base = load_pack(&base_path)?;
    let evidence = output.with_extension("evidence");
    let source = fs::read_to_string(source)?;
    let candidate = if base_path.is_dir() {
        // The base keeps its IDs, so the candidate links with the same ledger.
        let mut ledger = IdLedger::read(&base_path.join(LEDGER_FILE), false)?;
        draft_published_release(&source, &evidence, archive, &mut ledger)?
    } else {
        load_cardpack(&draft_published_artifact(&source, &evidence, archive)?)?
    };
    let identical = base.manifest.catalog_hash == candidate.manifest.catalog_hash;
    let (registry_changes, differing_cards) = if identical {
        (Vec::new(), Vec::new())
    } else {
        (
            registry_changes(&base.catalog.registries, &candidate.catalog.registries),
            differing(&base.catalog, &candidate.catalog),
        )
    };
    let identity = Identity {
        identical,
        base_catalog_hash: format_hash(base.manifest.catalog_hash.0),
        candidate_catalog_hash: format_hash(candidate.manifest.catalog_hash.0),
        cards: candidate.catalog.cards.len(),
        registry_changes,
        differing_cards,
    };
    fs::write(&output, serde_json::to_string_pretty(&identity)? + "\n")?;
    println!("{}", serde_json::to_string(&identity)?);
    Ok(())
}

/// `+name` and `-name` per semantic registry entry the candidate adds or drops, e.g. `subtypes +Attacking`.
fn registry_changes(
    base: &vizier_content_magic::SemanticRegistries,
    candidate: &vizier_content_magic::SemanticRegistries,
) -> Vec<String> {
    fn names<K>(
        registry: &vizier_content_magic::SemanticRegistry<K>,
    ) -> std::collections::BTreeSet<&str> {
        registry
            .entries()
            .iter()
            .map(|entry| entry.external_id.as_str())
            .collect()
    }
    let pairs = [
        (
            "supertypes",
            names(&base.supertypes),
            names(&candidate.supertypes),
        ),
        (
            "card_types",
            names(&base.card_types),
            names(&candidate.card_types),
        ),
        (
            "subtypes",
            names(&base.subtypes),
            names(&candidate.subtypes),
        ),
        (
            "keywords",
            names(&base.keywords),
            names(&candidate.keywords),
        ),
        (
            "mechanics",
            names(&base.mechanics),
            names(&candidate.mechanics),
        ),
    ];
    let mut found = Vec::new();
    for (registry, before, after) in pairs {
        found.extend(
            after
                .difference(&before)
                .map(|name| format!("{registry} +{name}")),
        );
        found.extend(
            before
                .difference(&after)
                .map(|name| format!("{registry} -{name}")),
        );
    }
    found
}

/// The Oracle IDs of cards whose definition, faces or face abilities differ, in catalog order, at most
/// `LISTED`; every card when the catalogs hold different cards.
fn differing(
    base: &vizier_content_magic::DefinitionCatalog,
    candidate: &vizier_content_magic::DefinitionCatalog,
) -> Vec<String> {
    let mut found = Vec::new();
    for (left, right) in base.cards.iter().zip(candidate.cards.iter()) {
        let faces = |catalog: &vizier_content_magic::DefinitionCatalog,
                     card: &vizier_content_magic::CardDefinition| {
            card.faces
                .iter()
                .map(|face| catalog.face(*face).cloned())
                .collect::<Vec<_>>()
        };
        if left != right || faces(base, left) != faces(candidate, right) {
            found.push(right.oracle_id.clone());
        }
        if found.len() >= LISTED {
            break;
        }
    }
    if found.is_empty() && base.cards.len() != candidate.cards.len() {
        found.push(format!(
            "catalogs hold {} and {} cards",
            base.cards.len(),
            candidate.cards.len()
        ));
    }
    if found.is_empty() {
        found.push(
            "the cards and faces agree; their abilities, programs or registries differ".to_owned(),
        );
    }
    found
}
