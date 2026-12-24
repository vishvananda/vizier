//! Continuous contribution IDs retain their modal branch scope.
use super::{CatalogBuilder, CatalogError, CompiledAbility, ProgramId};

impl CatalogBuilder {
    pub(super) fn mode_continuous(
        &mut self,
        ability: &CompiledAbility,
    ) -> Result<Vec<Vec<ProgramId>>, CatalogError> {
        ability
            .modes
            .iter()
            .map(|mode| {
                mode.continuous_programs
                    .iter()
                    .map(|continuous| {
                        let id = self.catalog.reserve_program_id(
                            self.continuous_program_start + self.deferred_continuous_programs.len(),
                        )?;
                        self.deferred_continuous_programs
                            .push((id, continuous.clone()));
                        Ok(id)
                    })
                    .collect()
            })
            .collect()
    }
}
