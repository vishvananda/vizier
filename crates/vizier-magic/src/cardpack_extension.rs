//! Reuse an admitted parent's program work after checking its exact prefix.
use super::{CardPack, CardPackError, CoreCardTypes, permanent_types};
use std::sync::Arc;
use vizier_content_magic::{
    DefinitionCatalog, StaticRestriction, decode_static_cost_modifier,
    decode_static_mana_permission, decode_static_restriction,
};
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
        super::require_dense_catalog(&catalog)?;
        if !catalog.extends_without_relinking(parent.catalog())
            || ruleset.version() != parent.ruleset.version()
            || ruleset.native_registry() != parent.ruleset.native_registry()
            || !ruleset
                .capabilities()
                .is_superset(parent.ruleset.capabilities())
        {
            return Self::from_compiled_catalog(catalog, ruleset, canonical_hash);
        }
        // This gate retains its global face/token checks.
        permanent_types::verify(&catalog)?;
        let prefix = parent.catalog.programs.len();
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_programs_verified_at_load(catalog.programs.len() - prefix);
        let mut reports = parent.program_verification.as_ref().clone();
        let mut restrictions = parent.static_restrictions.as_ref().clone();
        let mut mana_permissions = parent.has_static_mana_permissions();
        let mut cost_modifiers = parent.has_static_cost_modifiers();
        let mut prohibits_expansions = parent.prohibits_expansions;
        let mut dredge_program = parent.dredge_program;
        let mut has_riot = parent.has_riot;
        for program in catalog.programs.iter().skip(prefix) {
            has_riot |= vizier_content_magic::riot::decode(program)
                == Some(vizier_content_magic::StaticOperation::Riot);
            reports.push(ruleset.verify(program).map_err(CardPackError::Ruleset)?);
            let restriction = decode_static_restriction(program).ok();
            prohibits_expansions |= matches!(
                restriction,
                Some(StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { .. })
            );
            if matches!(restriction, Some(StaticRestriction::Dredge { .. })) {
                dredge_program.get_or_insert(restrictions.len());
            }
            restrictions.push(restriction);
            mana_permissions |= decode_static_mana_permission(program).is_ok();
            cost_modifiers |= decode_static_cost_modifier(program).is_ok();
        }
        // The exact-prefix check above preserves every old ability and program.
        // Invocation support reads only those rows, so their admission survives;
        // new abilities still need checking, including uses of old programs.
        crate::game::verify_resolution_invocations_from(&catalog, parent.catalog.abilities.len())?;
        let core_types = CoreCardTypes::resolve(&catalog);
        let creature_types = Arc::new(
            vizier_content_magic::CREATURE_SUBTYPES
                .lines()
                .filter_map(|name| catalog.registries.subtypes.id_for(name))
                .collect(),
        );
        let aftermath_keyword = catalog.registries.keywords.id_for("Aftermath");
        let retrace_keyword = catalog.registries.keywords.id_for("Retrace");
        let bound_keywords =
            ["Daybound", "Nightbound"].map(|name| catalog.registries.keywords.id_for(name));
        let prowl_face = catalog
            .faces
            .iter()
            .find(|face| face.prowl_cost.is_some())
            .map(|face| face.id);
        let has_counted_mana_conditions = parent.has_counted_mana_conditions()
            || catalog
                .abilities
                .iter()
                .skip(parent.catalog.abilities.len())
                .any(super::counted_mana_condition);
        Ok(Self {
            prowl_face,
            has_riot,
            catalog: Arc::new(catalog),
            ruleset: Arc::new(ruleset),
            program_verification: Arc::new(reports),
            static_restrictions: Arc::new(restrictions),
            prohibits_expansions,
            dredge_program,
            payment_features: super::PaymentFeatures {
                static_mana_permissions: mana_permissions,
                static_cost_modifiers: cost_modifiers,
                counted_mana_conditions: has_counted_mana_conditions,
            },
            canonical_hash,
            core_types,
            creature_types,
            aftermath_keyword,
            retrace_keyword,
            bound_keywords,
        })
    }
}

#[cfg(test)]
#[path = "cardpack_extension_tests.rs"]
mod tests;
