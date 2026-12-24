//! Release IDs of catalog rows, which an authoring ledger keeps from one link
//! to the next.
//!
//! A row's key is its owner (a card, a token or a rules program), its table and
//! its place among the rows that the owner emits for that table. The IDs of one
//! table are exactly `0..count`: a row that is gone keeps its ID, so a table of
//! a later link can have gaps.

use std::collections::BTreeMap;

/// A definition table whose rows take a release ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowTable {
    Card,
    Face,
    Ability,
    Token,
    Cost,
    Program,
    Component,
    Printing,
}

impl RowTable {
    /// Each table at its index in an owner's ID lists.
    pub const ALL: [Self; 8] = [
        Self::Card,
        Self::Face,
        Self::Ability,
        Self::Token,
        Self::Cost,
        Self::Program,
        Self::Component,
        Self::Printing,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Face => "face",
            Self::Ability => "ability",
            Self::Token => "token",
            Self::Cost => "cost",
            Self::Program => "program",
            Self::Component => "component",
            Self::Printing => "printing",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Card => 0,
            Self::Face => 1,
            Self::Ability => 2,
            Self::Token => 3,
            Self::Cost => 4,
            Self::Program => 5,
            Self::Component => 6,
            Self::Printing => 7,
        }
    }
}

/// For each owner, the IDs of its rows in each table, in emission order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowIds {
    owners: BTreeMap<String, [Vec<u32>; 8]>,
}

impl RowIds {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.owners.is_empty()
    }

    /// Each owner with its ID lists, in owner order. The lists are in the order
    /// of [`RowTable::ALL`].
    pub fn owners(&self) -> impl Iterator<Item = (&str, &[Vec<u32>; 8])> {
        self.owners
            .iter()
            .map(|(owner, lists)| (owner.as_str(), lists))
    }

    /// Adds the lists of one owner. Returns false for an owner already present.
    pub fn insert_owner(&mut self, owner: String, lists: [Vec<u32>; 8]) -> bool {
        match self.owners.entry(owner) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(lists);
                true
            }
            std::collections::btree_map::Entry::Occupied(_) => false,
        }
    }

    /// The number of IDs that a table holds, resident and reserved.
    #[must_use]
    pub fn count(&self, table: RowTable) -> usize {
        self.owners
            .values()
            .map(|lists| lists[table.index()].len())
            .sum()
    }
}

/// The IDs of one link. With an empty ledger each row takes its position, as a
/// link without a ledger does, and the positions become the ledger.
pub(super) struct RowAllocation {
    ids: RowIds,
    keeps_ledger: bool,
    next: [u32; 8],
    owner: String,
    emitted: BTreeMap<String, [usize; 8]>,
}

impl RowAllocation {
    pub(super) fn new(ids: RowIds) -> Self {
        let next = RowTable::ALL
            .map(|table| u32::try_from(ids.count(table)).expect("ledger IDs are 32-bit"));
        Self {
            keeps_ledger: !ids.is_empty(),
            ids,
            next,
            owner: String::new(),
            emitted: BTreeMap::new(),
        }
    }

    pub(super) fn keeps_ledger(&self) -> bool {
        self.keeps_ledger
    }

    pub(super) fn begin_owner(&mut self, owner: &str) {
        owner.clone_into(&mut self.owner);
    }

    pub(super) fn owner(&self) -> &str {
        &self.owner
    }

    pub(super) fn into_ids(self) -> RowIds {
        self.ids
    }

    /// The ID of the next row that the current owner emits for a table.
    pub(super) fn next_row(&mut self, table: RowTable, position: u32) -> u32 {
        let emitted = self.emitted.entry(self.owner.clone()).or_default();
        let ordinal = emitted[table.index()];
        emitted[table.index()] += 1;
        let owner = self.owner.clone();
        self.claim(table, owner, ordinal, position)
    }

    /// The ID of the one row that an owner has in a table: its card or token.
    pub(super) fn single_row(&mut self, table: RowTable, owner: &str, position: u32) -> u32 {
        self.claim(table, owner.to_owned(), 0, position)
    }

    fn claim(&mut self, table: RowTable, owner: String, ordinal: usize, position: u32) -> u32 {
        let list = &mut self.ids.owners.entry(owner).or_default()[table.index()];
        if let Some(&id) = list.get(ordinal) {
            return id;
        }
        let id = if self.keeps_ledger {
            let id = self.next[table.index()];
            self.next[table.index()] += 1;
            id
        } else {
            position
        };
        list.push(id);
        id
    }
}
