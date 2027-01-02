//! Cold definition reachability over the canonical admitted content graph.
//!
//! This plans a release-wide ID closure; it neither relinks a smaller pack nor
//! changes match identity. Fragment admission and match inventories remain
//! separate boundaries. Callers must not disclose a private deck's closure.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    AbilityDefId, CardDefId, ComponentDefId, CostExprId, DefinitionCatalog, FaceDefId, PrintingId,
    ProgramId, TokenDefId,
};

#[path = "catalog_closure_ability.rs"]
mod ability;
#[path = "catalog_closure_card.rs"]
mod card;

/// One release-wide definition reference. Registries remain in the shared core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DefinitionRow {
    Card(CardDefId),
    Face(FaceDefId),
    Ability(AbilityDefId),
    Token(TokenDefId),
    Cost(CostExprId),
    Program(ProgramId),
    Component(ComponentDefId),
    Printing(PrintingId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosureError {
    MissingDefinition(DefinitionRow),
    Capacity,
}
impl std::fmt::Display for ClosureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid definition closure: {self:?}")
    }
}
impl std::error::Error for ClosureError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionClosure {
    catalog: vizier_core::Hash256,
    rows: BTreeSet<DefinitionRow>,
}
impl DefinitionClosure {
    #[must_use]
    pub const fn catalog_hash(&self) -> vizier_core::Hash256 {
        self.catalog
    }
    #[must_use]
    pub fn rows(&self) -> &BTreeSet<DefinitionRow> {
        &self.rows
    }
}

impl DefinitionCatalog {
    /// Derives the transitive definition closure of the declared physical cards.
    /// Tokens, dungeon choices and the basic lands are shared release-core
    /// content. There is no
    /// live-state or hidden-zone inspection here. Input and work are bounded by
    /// the selected catalog's actual row count, independent of the largest ID.
    /// # Errors
    /// Refuses an absent root/dependency or more root entries than catalog cards.
    pub fn definition_closure(
        &self,
        roots: &BTreeSet<CardDefId>,
    ) -> Result<DefinitionClosure, ClosureError> {
        DefinitionClosurePlanner::new(self).closure(roots)
    }
}

/// Reuses the cold owner index while producing many fragments from one release.
pub struct DefinitionClosurePlanner<'a> {
    catalog: &'a DefinitionCatalog,
    abilities_by_owner: BTreeMap<crate::AbilityOwner, Vec<AbilityDefId>>,
    /// The programs that the rules create for the initiative. The engine finds
    /// each by its value and takes the first row, so every match holds it.
    inherent_programs: Vec<ProgramId>,
    /// The emblem that a player gets as the Ring tempts them (rule 701.54c).
    /// No card names it, and the engine finds it by its identity. A program
    /// that tempts a player brings it.
    ring: Option<CardDefId>,
}
impl<'a> DefinitionClosurePlanner<'a> {
    #[must_use]
    pub fn new(catalog: &'a DefinitionCatalog) -> Self {
        let mut abilities_by_owner = BTreeMap::<_, Vec<_>>::new();
        for ability in &catalog.abilities {
            abilities_by_owner
                .entry(ability.owner)
                .or_default()
                .push(ability.id);
        }
        let inherent_programs = [
            crate::initiative_program::take(),
            crate::initiative_program::venture(),
        ]
        .iter()
        .filter_map(|program| catalog.programs.indexed().find(|row| row.1 == program))
        .filter_map(|(index, _)| u32::try_from(index).ok())
        .map(ProgramId::from_index)
        .collect();
        let ring = catalog
            .cards
            .iter()
            .map(|card| card.id)
            .find(|&card| crate::is_ring_emblem(catalog, card));
        Self {
            catalog,
            abilities_by_owner,
            inherent_programs,
            ring,
        }
    }
    /// Derives one closure without rebuilding the release's owner index.
    /// # Errors
    /// Refuses missing dependencies or a root inventory exceeding the catalog.
    pub fn closure(&self, roots: &BTreeSet<CardDefId>) -> Result<DefinitionClosure, ClosureError> {
        let catalog = self.catalog;
        if roots.len() > catalog.cards.len() {
            return Err(ClosureError::Capacity);
        }
        let mut seeds: Vec<_> = roots.iter().copied().map(DefinitionRow::Card).collect();
        seeds.extend(
            self.inherent_programs
                .iter()
                .copied()
                .map(DefinitionRow::Program),
        );
        seeds.extend(
            catalog
                .tokens
                .iter()
                .map(|token| DefinitionRow::Token(token.id)),
        );
        seeds.extend(catalog.dungeons.keys().copied().map(DefinitionRow::Card));
        // A game gives each basic land type the mana ability of the card with
        // that name, whether or not a deck holds the card.
        seeds.extend(
            crate::BasicLandType::ALL
                .into_iter()
                .filter_map(|land| catalog.id_for_name(land.oracle_name()))
                .map(DefinitionRow::Card),
        );
        Ok(DefinitionClosure {
            catalog: catalog.canonical_hash(),
            rows: self.reach(seeds, &BTreeSet::new())?,
        })
    }

    /// The rows that one card adds to a closure which already holds `known`.
    /// # Errors
    /// Refuses a missing dependency.
    pub(crate) fn added_by(
        &self,
        card: CardDefId,
        known: &DefinitionClosure,
    ) -> Result<BTreeSet<DefinitionRow>, ClosureError> {
        self.reach(vec![DefinitionRow::Card(card)], &known.rows)
    }

    fn reach(
        &self,
        seeds: Vec<DefinitionRow>,
        known: &BTreeSet<DefinitionRow>,
    ) -> Result<BTreeSet<DefinitionRow>, ClosureError> {
        let catalog = self.catalog;
        let mut pending = Vec::new();
        let mut rows = BTreeSet::new();
        for seed in seeds {
            if !known.contains(&seed) && rows.insert(seed) {
                pending.push(seed);
            }
        }
        while let Some(row) = pending.pop() {
            let mut add = |dependency| {
                if !known.contains(&dependency) && rows.insert(dependency) {
                    pending.push(dependency);
                }
            };
            let owner = match row {
                DefinitionRow::Face(id) => Some(crate::AbilityOwner::Face(id)),
                DefinitionRow::Token(id) => Some(crate::AbilityOwner::Token(id)),
                DefinitionRow::Card(_)
                | DefinitionRow::Ability(_)
                | DefinitionRow::Cost(_)
                | DefinitionRow::Program(_)
                | DefinitionRow::Component(_)
                | DefinitionRow::Printing(_) => None,
            };
            if let Some(abilities) = owner.and_then(|owner| self.abilities_by_owner.get(&owner)) {
                for &id in abilities {
                    add(DefinitionRow::Ability(id));
                }
            }
            if let DefinitionRow::Program(id) = row
                && let Some(ring) = self.ring
                && catalog.program(id).is_some_and(tempts)
            {
                add(DefinitionRow::Card(ring));
            }
            dependencies(catalog, row, &mut add)?;
        }
        Ok(rows)
    }
}

/// Calls `visit` with each program that the ability owns.
pub fn ability_programs(value: &crate::AbilityDefinition, mut visit: impl FnMut(ProgramId)) {
    ability::ability(value, &mut |row| {
        if let DefinitionRow::Program(id) = row {
            visit(id);
        }
    });
}

fn tempts(program: &vizier_rules::Program) -> bool {
    program
        .required_capabilities
        .contains(&vizier_rules::Capability::CoreAction(
            vizier_rules::ActionKind::RingTemptation,
        ))
}

fn dependencies(
    catalog: &DefinitionCatalog,
    row: DefinitionRow,
    add: &mut impl FnMut(DefinitionRow),
) -> Result<(), ClosureError> {
    let missing = ClosureError::MissingDefinition(row);
    match row {
        DefinitionRow::Card(id) => {
            card::card(catalog.card(id).ok_or(missing)?, add);
            if let Some(pair) = catalog.meld_pair(id) {
                for member in [pair.parts[0], pair.parts[1], pair.result] {
                    add(DefinitionRow::Card(member));
                }
            }
        }
        DefinitionRow::Face(id) => card::face(catalog.face(id).ok_or(missing)?, add),
        DefinitionRow::Ability(id) => ability::ability(catalog.ability(id).ok_or(missing)?, add),
        DefinitionRow::Token(id) => card::token(catalog.token(id).ok_or(missing)?, add),
        DefinitionRow::Component(id) => add(DefinitionRow::Card(
            catalog.component(id).ok_or(missing)?.card,
        )),
        DefinitionRow::Printing(id) => add(DefinitionRow::Card(
            catalog.printing(id).ok_or(missing)?.card,
        )),
        DefinitionRow::Cost(id) => {
            catalog.cost(id).ok_or(missing)?;
        }
        DefinitionRow::Program(id) => {
            let program = catalog.program(id).ok_or(missing)?;
            if let Some(
                grant @ (crate::GrantedCasting::FixedEscape { .. }
                | crate::GrantedCasting::FixedFlashback { .. }),
            ) = crate::casting_grant::restriction(&program.operations)
            {
                let cost = grant.fixed_cost_id(catalog).ok_or(missing)?;
                add(DefinitionRow::Cost(cost));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "catalog_closure_tests.rs"]
mod tests;
