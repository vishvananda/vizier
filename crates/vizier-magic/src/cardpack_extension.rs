//! Reuse an admitted parent's program work after checking its exact prefix.
use super::{CardPack, CardPackError, permanent_types};
use vizier_content_magic::{DefinitionCatalog, decode_static_restriction};
use vizier_core::Hash256;
use vizier_rules::Ruleset;

impl CardPack {
    /// Admit a trusted compiler result, reusing only unchanged parent programs.
    /// Catalog structure and rendering must already have passed compiler admission,
    /// as for `from_compiled_catalog`. The parent is an admitted runtime pack;
    /// neither the supplied identity nor a claimed prefix length is evidence.
    /// Changed definitions or verifier inputs take ordinary full admission.
    ///
    /// # Errors
    /// Returns the same runtime admission failures as `from_compiled_catalog`.
    #[doc(hidden)]
    pub fn from_compiled_catalog_extending(
        parent: &Self,
        catalog: DefinitionCatalog,
        ruleset: Ruleset,
        canonical_hash: Hash256,
    ) -> Result<Self, CardPackError> {
        // Only the extension of a whole release with reserved IDs keeps gaps.
        if parent.match_content.is_some() || parent.catalog.has_dense_tables() {
            super::require_dense_catalog(&catalog)?;
        }
        // A match pack has gaps in its tables and the flags of a larger
        // release, so it is not evidence for a prefix.
        if parent.match_content.is_some()
            || !catalog.extends_without_relinking(parent.catalog())
            || ruleset.version() != parent.ruleset.version()
            || ruleset.native_registry() != parent.ruleset.native_registry()
            || !ruleset
                .capabilities()
                .is_superset(parent.ruleset.capabilities())
        {
            return Self::from_release_catalog(catalog, ruleset, canonical_hash);
        }
        // This gate retains its global face/token checks.
        permanent_types::verify(&catalog)?;
        let prefix = parent.catalog.programs.len();
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_programs_verified_at_load(catalog.programs.len() - prefix);
        let mut reports = parent.program_verification.as_ref().clone();
        let mut restrictions = parent.static_restrictions.as_ref().clone();
        for program in catalog.programs.iter().skip(prefix) {
            reports.push(ruleset.verify(program).map_err(CardPackError::Ruleset)?);
            restrictions.push(decode_static_restriction(program).ok());
        }
        // The exact-prefix check above preserves every old ability and program.
        // Invocation support reads only those rows, so their admission survives;
        // new abilities still need checking, including uses of old programs.
        crate::game::verify_resolution_invocations_from(&catalog, parent.catalog.abilities.len())?;
        let flags = parent.flags.extended(
            &catalog,
            prefix,
            parent.catalog.abilities.len(),
            parent.catalog.faces.len(),
        );
        let graveyard = (
            Self::graveyard_cast_index(&catalog, Some(parent)),
            Self::graveyard_entry_index(&catalog, Some(parent)),
            Self::graveyard_watch_index(&catalog, Some(parent)),
        );
        Ok(Self::assemble(
            catalog,
            ruleset,
            canonical_hash,
            reports,
            restrictions,
            flags,
            graveyard,
        ))
    }
}

#[cfg(test)]
#[path = "cardpack_extension_tests.rs"]
mod tests;
