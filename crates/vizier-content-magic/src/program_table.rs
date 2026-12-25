//! Immutable program rows and their dense, borrowed execution plans.
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, OnceLock, Weak};

use crate::{ProgramId, StaticOperation, StaticProgramError};
use vizier_rules::Program;

type Plan = Result<Arc<[StaticOperation]>, StaticProgramError>;

#[derive(Clone, Default)]
struct Storage {
    rows: crate::CatalogTable<Program>,
    plans: OnceLock<crate::CatalogTable<OnceLock<Plan>>>,
    /// Whether a row replaces a move into a graveyard.
    graveyard_exile: OnceLock<bool>,
    /// Whether a row limits the cards a player can draw each turn.
    draw_limits: OnceLock<bool>,
}

/// Shared program definitions. Appending preserves prepared prefix rows;
/// arbitrary authoring edits discard derived plans before exposing mutation.
#[derive(Clone, Default)]
pub struct ProgramTable {
    storage: Arc<Storage>,
    prefix: Option<Weak<Storage>>,
}

impl std::fmt::Debug for ProgramTable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("ProgramTable")
            .field(&self.storage.rows)
            .finish()
    }
}
impl PartialEq for ProgramTable {
    fn eq(&self, other: &Self) -> bool {
        self.storage.rows == other.storage.rows
    }
}
impl Eq for ProgramTable {}

impl From<Vec<Program>> for ProgramTable {
    fn from(rows: Vec<Program>) -> Self {
        Self::from(crate::CatalogTable::from(rows))
    }
}
impl From<crate::CatalogTable<Program>> for ProgramTable {
    fn from(rows: crate::CatalogTable<Program>) -> Self {
        Self {
            storage: Arc::new(Storage {
                rows,
                plans: OnceLock::new(),
                graveyard_exile: OnceLock::new(),
                draw_limits: OnceLock::new(),
            }),
            prefix: None,
        }
    }
}
impl Deref for ProgramTable {
    type Target = crate::CatalogTable<Program>;
    fn deref(&self) -> &Self::Target {
        &self.storage.rows
    }
}
impl DerefMut for ProgramTable {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.prefix = None;
        let storage = Arc::make_mut(&mut self.storage);
        storage.plans.take();
        storage.graveyard_exile.take();
        storage.draw_limits.take();
        &mut storage.rows
    }
}
impl<'a> IntoIterator for &'a ProgramTable {
    type Item = &'a Program;
    type IntoIter = crate::catalog_table::Iter<'a, Program>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a> IntoIterator for &'a mut ProgramTable {
    type Item = &'a mut Program;
    type IntoIter = std::slice::IterMut<'a, Program>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
impl IntoIterator for ProgramTable {
    type Item = Program;
    type IntoIter = std::vec::IntoIter<Program>;
    fn into_iter(self) -> Self::IntoIter {
        Arc::unwrap_or_clone(self.storage).rows.into_iter()
    }
}

impl ProgramTable {
    fn preserve_prefix(&mut self) {
        if Arc::strong_count(&self.storage) > 1 {
            self.prefix = Some(Arc::downgrade(&self.storage));
        }
    }

    pub(crate) fn extends(&self, parent: &Self) -> bool {
        self.shares_storage(parent)
            || self
                .prefix
                .as_ref()
                .is_some_and(|prefix| prefix.ptr_eq(&Arc::downgrade(&parent.storage)))
            || self.storage.rows.extends(&parent.storage.rows)
    }

    pub(crate) fn shares_storage(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.storage, &other.storage)
    }

    /// Append without invalidating plans for the unchanged prefix.
    pub fn push(&mut self, program: Program) {
        self.preserve_prefix();
        let storage = Arc::make_mut(&mut self.storage);
        storage.rows.push(program);
        storage.graveyard_exile.take();
        storage.draw_limits.take();
        if let Some(plans) = storage.plans.get_mut() {
            plans.push(OnceLock::new());
        }
    }

    /// Append without invalidating plans for the unchanged prefix.
    pub fn append(&mut self, programs: &mut Vec<Program>) {
        if programs.is_empty() {
            return;
        }
        self.preserve_prefix();
        let storage = Arc::make_mut(&mut self.storage);
        storage.rows.append(programs);
        storage.graveyard_exile.take();
        storage.draw_limits.take();
        if let Some(plans) = storage.plans.get_mut() {
            while plans.len() < storage.rows.len() {
                plans.push(OnceLock::new());
            }
        }
    }

    /// Whether a program of this table limits how many cards a player can draw
    /// each turn.
    #[must_use]
    pub fn has_draw_limits(&self) -> bool {
        *self.storage.draw_limits.get_or_init(|| {
            self.storage.rows.iter().any(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::EmitRestriction {
                            kind: vizier_rules::RestrictionKind::DrawLimitPerTurn,
                            ..
                        }
                    )
                })
            })
        })
    }

    /// Whether a program of this table can exile an object that would go to a
    /// graveyard. A move asks this once before it reads each permanent.
    #[must_use]
    pub fn replaces_graveyard_moves(&self) -> bool {
        *self.storage.graveyard_exile.get_or_init(|| {
            self.storage.rows.iter().any(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::EmitGraveyardExile { .. }
                            | vizier_rules::Operation::EmitRestriction {
                                kind:
                                    vizier_rules::RestrictionKind::DyingSourceToLibrary
                                    | vizier_rules::RestrictionKind::SourceToLibraryShuffled
                                    | vizier_rules::RestrictionKind::SourceLeavesBattlefieldExile,
                                ..
                            }
                            | vizier_rules::Operation::ConstCapturedRule {
                                value: vizier_rules::CapturedRuleKind::ExileOwnedCardsInsteadOfGraveyard,
                                ..
                            }
                    )
                })
            })
        })
    }

    pub(crate) fn static_operations(
        &self,
        id: ProgramId,
    ) -> Result<&[StaticOperation], StaticProgramError> {
        let index = usize::try_from(id.index()).map_err(|_| StaticProgramError)?;
        let program = self.storage.rows.get(index).ok_or(StaticProgramError)?;
        let plans = self
            .storage
            .plans
            .get_or_init(|| self.storage.rows.map(|_| OnceLock::new()));
        plans[index]
            .get_or_init(|| crate::decode_static_operations(program).map(Arc::from))
            .as_deref()
            .map_err(|error| *error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_programs_prepare_only_resident_plans_at_original_indices() {
        let catalog = crate::test_packs::supported().catalog;
        let program = catalog
            .programs
            .iter()
            .find(|p| crate::decode_static_operations(p).is_ok())
            .unwrap()
            .clone();
        let mut table = ProgramTable::from(
            crate::CatalogTable::from_indexed(vec![
                (99, program.clone()),
                (1_000_000, program.clone()),
            ])
            .unwrap(),
        );
        let id = ProgramId::from_index(1_000_000);
        let expected = crate::decode_static_operations(&program).unwrap();
        assert_eq!(table.static_operations(id).unwrap(), expected);
        assert!(table.static_operations(ProgramId::from_index(0)).is_err());
        assert_eq!(table.storage.plans.get().unwrap().len(), 2);
        let mut child = table.clone();
        child.push(program.clone());
        assert_eq!(
            child
                .static_operations(ProgramId::from_index(1_000_001))
                .unwrap(),
            expected
        );
        assert_eq!(table.storage.plans.get().unwrap().len(), 2);
        table[1_000_000].operations.clear();
        assert!(table.static_operations(id).is_err());
        assert_eq!(child.static_operations(id).unwrap(), expected);
        child.append(&mut vec![program]);
        assert_eq!(
            child
                .static_operations(ProgramId::from_index(1_000_002))
                .unwrap(),
            expected
        );
        assert_eq!(child.storage.plans.get().unwrap().len(), 4);
    }
    #[test]
    fn appended_programs_share_rows_and_prepared_prefix_plans() {
        let catalog = crate::test_packs::supported().catalog;
        let program = catalog
            .programs
            .iter()
            .find(|row| crate::decode_static_operations(row).is_ok())
            .unwrap()
            .clone();
        let base = ProgramTable::from(vec![program.clone(); 2048]);
        let id = ProgramId::from_index(100);
        let plan = base.static_operations(id).unwrap();
        let mut child = base.clone();
        child.push(program);
        assert!(std::ptr::eq(&raw const base[100], &raw const child[100]));
        assert!(std::ptr::eq(plan, child.static_operations(id).unwrap()));
        assert!(std::ptr::eq(
            &raw const base.storage.plans.get().unwrap()[100],
            &raw const child.storage.plans.get().unwrap()[100]
        ));
        assert!(child.extends(&base));
        child[100].operations.clear();
        assert!(child.static_operations(id).is_err());
        assert!(!child.extends(&base));
        assert!(base.static_operations(id).is_ok());
    }
}
