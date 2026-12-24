//! The authoring ID ledger: a checked text file that maps each stable key to
//! the release ID that a link must keep.
//!
//! The file holds one line for each name of a registry and one line for each
//! owner of catalog rows, in a stable order:
//!
//! ```text
//! vizier-id-ledger 1
//! name <namespace> <ID> <name>
//! rows <owner> <table>=<ID>,<ID> <table>=<ID>
//! ```
//!
//! The fields are separated by tabs. The IDs of a namespace or a table are
//! exactly `0..count`. A key that the corpus no longer has keeps its line, so
//! its ID stays reserved.
//!
//! # Joining two branches
//!
//! Keep the ledger of the branch that is already published, discard the other
//! branch's ledger and link the merged corpus with it. The new keys of the
//! other branch then take the next free IDs. A textual merge of two ledgers that
//! both allocated in one table holds one ID twice and is refused by name.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fmt::Write as _;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use vizier_content_magic::{CatalogError, RowIds, RowTable, SemanticRegistries, SemanticRegistry};

const HEADER: &str = "vizier-id-ledger 1";
const NAMESPACES: [&str; 6] = [
    "supertype",
    "card_type",
    "subtype",
    "keyword",
    "mechanic",
    "card_name",
];

/// The release IDs that the last link gave, by stable key. The empty ledger
/// lets a link give the IDs that it gives without one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdLedger {
    /// Each namespace's names, at the position that is their ID.
    names: [Vec<String>; 6],
    rows: RowIds,
}

/// Why a ledger file is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    Header,
    /// A line that states no name and no rows, by its number.
    Line(usize),
    DuplicateKey(String),
    DuplicateId {
        table: &'static str,
        id: u32,
        first: String,
        second: String,
    },
    MissingId {
        table: &'static str,
        id: u32,
    },
    /// No file is at the path, and the release is not the first one.
    Absent(PathBuf),
    /// A file is at the path of a first release, which has no ledger yet.
    Present(PathBuf),
    Unreadable(PathBuf, ErrorKind),
}

impl fmt::Display for LedgerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Header => write!(formatter, "the ID ledger does not start with `{HEADER}`"),
            Self::Line(line) => write!(formatter, "ID ledger line {line} is malformed"),
            Self::DuplicateKey(key) => write!(formatter, "the ID ledger lists {key} twice"),
            Self::DuplicateId {
                table,
                id,
                first,
                second,
            } => write!(
                formatter,
                "the ID ledger gives {table} ID {id} to both {first} and {second}"
            ),
            Self::MissingId { table, id } => write!(
                formatter,
                "the ID ledger has no key for {table} ID {id}; a key that is gone keeps its line"
            ),
            Self::Absent(path) => write!(
                formatter,
                "there is no ID ledger at {}; only a first release starts without one",
                path.display()
            ),
            Self::Present(path) => write!(
                formatter,
                "the ID ledger {} exists, so this is not a first release",
                path.display()
            ),
            Self::Unreadable(path, kind) => write!(
                formatter,
                "cannot read the ID ledger {}: {kind}",
                path.display()
            ),
        }
    }
}
impl std::error::Error for LedgerError {}

impl IdLedger {
    /// Reads the ledger of the last release. The first release has no ledger
    /// yet: its caller says so, and the ledger starts empty.
    ///
    /// # Errors
    /// Refuses a path with no file unless this is the first release, a file at
    /// the path of a first release and a file that the parser refuses.
    pub fn read(path: &Path, first_release: bool) -> Result<Self, LedgerError> {
        match std::fs::read_to_string(path) {
            Ok(_) if first_release => Err(LedgerError::Present(path.to_owned())),
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == ErrorKind::NotFound && first_release => {
                Ok(Self::default())
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                Err(LedgerError::Absent(path.to_owned()))
            }
            Err(error) => Err(LedgerError::Unreadable(path.to_owned(), error.kind())),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.names.iter().all(Vec::is_empty)
    }

    pub(crate) fn rows(&self) -> &RowIds {
        &self.rows
    }

    /// The ledger of a finished link.
    pub(crate) fn of(registries: &SemanticRegistries, rows: RowIds) -> Self {
        fn names<K>(registry: &SemanticRegistry<K>) -> Vec<String> {
            registry
                .entries()
                .iter()
                .map(|entry| entry.external_id.clone())
                .collect()
        }
        Self {
            names: [
                names(&registries.supertypes),
                names(&registries.card_types),
                names(&registries.subtypes),
                names(&registries.keywords),
                names(&registries.mechanics),
                names(&registries.card_names),
            ],
            rows,
        }
    }

    /// The registries whose IDs a link must keep, or none for the empty ledger.
    pub(crate) fn registries(&self) -> Result<Option<SemanticRegistries>, CatalogError> {
        if self.is_empty() {
            return Ok(None);
        }
        let [
            supertypes,
            card_types,
            subtypes,
            keywords,
            mechanics,
            card_names,
        ] = &self.names;
        Ok(Some(SemanticRegistries {
            supertypes: SemanticRegistry::from_ordered_names(supertypes)?,
            card_types: SemanticRegistry::from_ordered_names(card_types)?,
            subtypes: SemanticRegistry::from_ordered_names(subtypes)?,
            keywords: SemanticRegistry::from_ordered_names(keywords)?,
            mechanics: SemanticRegistry::from_ordered_names(mechanics)?,
            card_names: SemanticRegistry::from_ordered_names(card_names)?,
        }))
    }

    /// The file text: names by namespace and name, then rows by owner.
    ///
    /// # Panics
    /// Never: a `String` takes every write.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for (namespace, names) in NAMESPACES.iter().zip(&self.names) {
            let mut sorted = names.iter().enumerate().collect::<Vec<_>>();
            sorted.sort_by_key(|(_, name)| *name);
            for (id, name) in sorted {
                writeln!(text, "name\t{namespace}\t{id}\t{name}").expect("String write");
            }
        }
        for (owner, lists) in self.rows.owners() {
            write!(text, "rows\t{owner}").expect("String write");
            for (table, ids) in RowTable::ALL.iter().zip(lists) {
                if ids.is_empty() {
                    continue;
                }
                let ids = ids.iter().map(u32::to_string).collect::<Vec<_>>();
                write!(text, "\t{}={}", table.name(), ids.join(",")).expect("String write");
            }
            text.push('\n');
        }
        text
    }

    /// # Errors
    /// Refuses a malformed line, a key listed twice, an ID given to two keys
    /// and an ID that no key holds.
    pub fn parse(text: &str) -> Result<Self, LedgerError> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(LedgerError::Header);
        }
        let mut names: [Vec<(u32, String)>; 6] = Default::default();
        let mut seen = [(); 6].map(|()| BTreeSet::new());
        let mut rows = RowIds::default();
        let mut row_ids: [Vec<(u32, String)>; 8] = Default::default();
        for (number, line) in (2..).zip(lines) {
            let malformed = || LedgerError::Line(number);
            let (kind, rest) = line.split_once('\t').ok_or_else(malformed)?;
            match kind {
                "name" => {
                    let mut fields = rest.splitn(3, '\t');
                    let namespace = fields.next().ok_or_else(malformed)?;
                    let index = NAMESPACES
                        .iter()
                        .position(|known| *known == namespace)
                        .ok_or_else(malformed)?;
                    let id = fields
                        .next()
                        .and_then(|id| id.parse().ok())
                        .ok_or_else(malformed)?;
                    let name = fields.next().ok_or_else(malformed)?;
                    if !seen[index].insert(name) {
                        return Err(LedgerError::DuplicateKey(format!("{namespace} `{name}`")));
                    }
                    names[index].push((id, name.to_owned()));
                }
                "rows" => {
                    let mut fields = rest.split('\t');
                    let owner = fields
                        .next()
                        .filter(|owner| !owner.is_empty())
                        .ok_or_else(malformed)?;
                    let mut lists: [Vec<u32>; 8] = Default::default();
                    for field in fields {
                        let (name, ids) = field.split_once('=').ok_or_else(malformed)?;
                        let index = RowTable::ALL
                            .iter()
                            .position(|table| table.name() == name)
                            .filter(|index| lists[*index].is_empty())
                            .ok_or_else(malformed)?;
                        for id in ids.split(',') {
                            let id = id.parse().map_err(|_| malformed())?;
                            lists[index].push(id);
                            row_ids[index].push((id, owner.to_owned()));
                        }
                    }
                    if !rows.insert_owner(owner.to_owned(), lists) {
                        return Err(LedgerError::DuplicateKey(owner.to_owned()));
                    }
                }
                _ => return Err(malformed()),
            }
        }
        for (table, mut ids) in RowTable::ALL.iter().zip(row_ids) {
            require_each_id_once(table.name(), &mut ids)?;
        }
        for (namespace, ids) in NAMESPACES.iter().zip(&mut names) {
            require_each_id_once(namespace, ids)?;
        }
        Ok(Self {
            names: names.map(|names| names.into_iter().map(|(_, name)| name).collect()),
            rows,
        })
    }
}

/// Sorts a table's IDs with their keys and requires them to be `0..count`.
fn require_each_id_once(table: &'static str, ids: &mut [(u32, String)]) -> Result<(), LedgerError> {
    ids.sort();
    let mut holders = BTreeMap::new();
    for (id, key) in ids.iter() {
        if let Some(first) = holders.insert(*id, key) {
            return Err(LedgerError::DuplicateId {
                table,
                id: *id,
                first: first.clone(),
                second: key.clone(),
            });
        }
    }
    for (expected, (id, _)) in (0..).zip(ids.iter()) {
        if *id != expected {
            return Err(LedgerError::MissingId {
                table,
                id: expected,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "catalog_ledger_tests.rs"]
mod tests;
