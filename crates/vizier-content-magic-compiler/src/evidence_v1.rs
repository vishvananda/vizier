//! Retained per-card graph and syntax evidence. The registry inventory is global.
use crate::{CompiledCard, card_syntax_evidence, syntax_evidence};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use vizier_content_text::{
    evidence::{self as shared, RecordError},
    syntax_evidence::SyntaxEvidence,
    syntax_evidence_json,
};
use vizier_core::{CanonicalHasher, Hash256};
use vizier_rules::Ruleset;

pub use crate::evidence::EVIDENCE_VERSION as VERSION;
const MAX_BYTES: usize = 16 * 1024 * 1024;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subject {
    pub oracle_id: String,
    pub binding: Binding,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Binding {
    Ability {
        definition: u32,
        face_index: u32,
        ordinal: u32,
        clause_index: Option<u32>,
        syntax_form: String,
        mechanic_id: String,
        occurrence: u32,
    },
    Frame {
        card: u32,
        face: u32,
        face_index: u32,
        clause_index: u32,
        occurrence: u32,
    },
}
impl From<&syntax_evidence::UseKey> for Binding {
    fn from(key: &syntax_evidence::UseKey) -> Self {
        match key {
            syntax_evidence::UseKey::Ability {
                ability,
                face_index,
                ordinal,
                clause_index,
                syntax_form,
                mechanic_id,
                occurrence,
            } => Self::Ability {
                definition: ability.index(),
                face_index: *face_index,
                ordinal: *ordinal,
                clause_index: *clause_index,
                syntax_form: syntax_form.clone(),
                mechanic_id: mechanic_id.clone(),
                occurrence: *occurrence,
            },
            syntax_evidence::UseKey::Frame {
                card,
                face,
                face_index,
                clause_index,
                occurrence,
            } => Self::Frame {
                card: card.index(),
                face: face.index(),
                face_index: *face_index,
                clause_index: *clause_index,
                occurrence: *occurrence,
            },
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub structured_import_hash: Hash256,
    pub catalog_hash: Hash256,
    pub semantic_catalog_hash: Hash256,
    pub ruleset_hash: Hash256,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub(crate) base_ruleset_hash: Hash256,
    pub(crate) cards: BTreeMap<String, Card>,
    pub(crate) syntax: SyntaxEvidence<Subject>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Capacity,
    Json(String),
    Version(u32),
    WrongGame,
    InvalidHash,
    InvalidIdentity(String),
    LocalCard,
    Draft(String),
    BaseRuleset,
    Card(RecordError<String>),
    Syntax(vizier_content_text::syntax_evidence::Error<Subject>),
    Carrier(Subject),
    Binding(Subject),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Magic evidence v1: {self:?}")
    }
}
impl std::error::Error for Error {}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u32,
    game: String,
    base_ruleset_hash: String,
    cards: Vec<CardRecord>,
    syntax: syntax_evidence_json::Document<Subject>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CardRecord {
    oracle_id: String,
    structured_import_hash: String,
    catalog_hash: String,
    semantic_catalog_hash: String,
    ruleset_hash: String,
}
#[derive(Deserialize)]
struct Header {
    version: u32,
}
fn parse_hash(value: &str) -> Result<Hash256, Error> {
    shared::parse_hash(value).ok_or(Error::InvalidHash)
}
impl Manifest {
    #[must_use]
    pub fn card_ids(&self) -> std::collections::BTreeSet<String> {
        self.cards.keys().cloned().collect()
    }

    /// Parse retained evidence independently of compilation.
    /// # Errors
    /// Refuses unsupported envelopes, malformed records, duplicates and foreign carriers.
    pub fn from_text(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(Error::Capacity);
        }
        let header: Header = serde_json::from_str(text).map_err(|e| Error::Json(e.to_string()))?;
        if header.version != VERSION {
            return Err(Error::Version(header.version));
        }
        let doc: Document = serde_json::from_str(text).map_err(|e| Error::Json(e.to_string()))?;
        if doc.game != "magic" {
            return Err(Error::WrongGame);
        }
        let mut cards = BTreeMap::new();
        for card in doc.cards {
            if crate::card_identity(&card.oracle_id, None).is_none() {
                return Err(Error::InvalidIdentity(card.oracle_id));
            }
            let value = Card {
                structured_import_hash: parse_hash(&card.structured_import_hash)?,
                catalog_hash: parse_hash(&card.catalog_hash)?,
                semantic_catalog_hash: parse_hash(&card.semantic_catalog_hash)?,
                ruleset_hash: parse_hash(&card.ruleset_hash)?,
            };
            shared::insert_record(&mut cards, card.oracle_id, value).map_err(Error::Card)?;
        }
        let syntax = doc.syntax.into_evidence().map_err(|error| match error {
            syntax_evidence_json::Error::InvalidHash => Error::InvalidHash,
            syntax_evidence_json::Error::Syntax(error) => Error::Syntax(error),
        })?;
        for (key, receipt) in syntax.uses() {
            match &key.binding {
                Binding::Ability {
                    syntax_form,
                    mechanic_id,
                    ..
                } if syntax_form.is_empty() || mechanic_id.is_empty() => {
                    return Err(Error::Binding(key.clone()));
                }
                Binding::Ability { .. } | Binding::Frame { .. } => {}
            }
            if cards
                .get(&key.oracle_id)
                .is_none_or(|c| c.catalog_hash != receipt.carrier_hash)
            {
                return Err(Error::Carrier(key.clone()));
            }
        }
        Ok(Self {
            base_ruleset_hash: parse_hash(&doc.base_ruleset_hash)?,
            cards,
            syntax,
        })
    }
    /// Serialize in canonical card and binding order.
    /// # Panics
    /// Only if the primitive JSON schema gains an unserializable field.
    #[must_use]
    pub fn to_text(&self) -> String {
        let doc = Document {
            version: VERSION,
            game: "magic".into(),
            base_ruleset_hash: shared::format_hash(self.base_ruleset_hash),
            cards: self
                .cards
                .iter()
                .map(|(id, card)| CardRecord {
                    oracle_id: id.clone(),
                    structured_import_hash: shared::format_hash(card.structured_import_hash),
                    catalog_hash: shared::format_hash(card.catalog_hash),
                    semantic_catalog_hash: shared::format_hash(card.semantic_catalog_hash),
                    ruleset_hash: shared::format_hash(card.ruleset_hash),
                })
                .collect(),
            syntax: syntax_evidence_json::Document::from_evidence(&self.syntax),
        };
        serde_json::to_string_pretty(&doc).expect("evidence contains only JSON primitives") + "\n"
    }
    #[must_use]
    pub fn canonical_hash(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-magic-evidence-v1");
        hash.u32(VERSION);
        hash.hash(self.base_ruleset_hash);
        hash.u64(self.cards.len() as u64);
        for (id, card) in &self.cards {
            hash.bytes(id.as_bytes());
            hash.hash(card.structured_import_hash);
            hash.hash(card.catalog_hash);
            hash.hash(card.semantic_catalog_hash);
            hash.hash(card.ruleset_hash);
        }
        self.syntax.hash_into(&mut hash, hash_subject);
        hash.finish()
    }
    /// Compare independently retained metadata with freshly admitted source.
    /// # Errors
    /// Refuses profile drift and missing, stale or extra card/binding records.
    pub fn verify(&self, expected: &Self) -> Result<(), Error> {
        if self.base_ruleset_hash != expected.base_ruleset_hash {
            return Err(Error::BaseRuleset);
        }
        shared::verify_records(&self.cards, &expected.cards).map_err(Error::Card)?;
        self.syntax.verify(&expected.syntax).map_err(Error::Syntax)
    }
}
/// Draft complete independent graphs and checked receipts; this does not promote them.
/// # Errors
/// Refuses local identities and any card, graph or syntax admission failure.
pub fn draft(cards: &[CompiledCard], base: &Ruleset) -> Result<Manifest, Error> {
    if cards.iter().any(|card| card.card.local_id.is_some()) {
        return Err(Error::LocalCard);
    }
    let admitted =
        card_syntax_evidence::draft(cards, base).map_err(|e| Error::Draft(e.to_string()))?;
    let mut records = BTreeMap::new();
    let mut uses = Vec::new();
    for source in cards {
        let id = &source.card.oracle_id;
        let card = &admitted[&card_syntax_evidence::CardKey::Oracle(id.clone())];
        shared::insert_record(
            &mut records,
            id.clone(),
            Card {
                structured_import_hash: source.structured_evidence_hash(),
                catalog_hash: card.catalog_hash,
                semantic_catalog_hash: card.semantic_catalog_hash,
                ruleset_hash: card.ruleset_hash,
            },
        )
        .map_err(Error::Card)?;
        uses.extend(card.syntax.uses().iter().map(|(key, receipt)| {
            (
                Subject {
                    oracle_id: id.clone(),
                    binding: Binding::from(key),
                },
                receipt.clone(),
            )
        }));
    }
    Ok(Manifest {
        base_ruleset_hash: base.hash(),
        cards: records,
        syntax: SyntaxEvidence::new(syntax_evidence::inventory(), uses).map_err(Error::Syntax)?,
    })
}
fn hash_subject(hash: &mut CanonicalHasher, key: &Subject) {
    hash.bytes(key.oracle_id.as_bytes());
    match &key.binding {
        Binding::Ability {
            definition,
            face_index,
            ordinal,
            clause_index,
            syntax_form,
            mechanic_id,
            occurrence,
        } => {
            hash.tag(0);
            hash.u32(*definition);
            hash.u32(*face_index);
            hash.u32(*ordinal);
            match clause_index {
                None => hash.tag(0),
                Some(index) => {
                    hash.tag(1);
                    hash.u32(*index);
                }
            }
            hash.bytes(syntax_form.as_bytes());
            hash.bytes(mechanic_id.as_bytes());
            hash.u32(*occurrence);
        }
        Binding::Frame {
            card,
            face,
            face_index,
            clause_index,
            occurrence,
        } => {
            hash.tag(1);
            hash.u32(*card);
            hash.u32(*face);
            hash.u32(*face_index);
            hash.u32(*clause_index);
            hash.u32(*occurrence);
        }
    }
}

#[cfg(test)]
#[path = "evidence_v1_tests.rs"]
mod tests;
