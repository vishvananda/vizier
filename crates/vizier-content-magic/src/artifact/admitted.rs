//! Immutable evidence for incremental compiler admission. A hash is never proof.
use std::sync::Arc;

use super::{
    ArtifactError, CatalogRulesTextPolicy, ValidatedCardPackArtifact, validate_admissible_catalog,
};
use crate::{AbilityOwner, DefinitionCatalog};
use vizier_rules::Ruleset;

/// A catalog that has passed ordinary structural and program admission.
/// The snapshot is private and immutable; mutable authoring catalogs cannot
/// retain this evidence across edits. This certifies synthetic-overlay policy,
/// not complete rendering, promotion coverage, or artifact provenance.
#[derive(Debug, Clone)]
pub struct AdmittedCatalog(Arc<Inputs>);

#[derive(Debug)]
struct Inputs {
    catalog: DefinitionCatalog,
    ruleset: Ruleset,
}

impl AdmittedCatalog {
    /// Independently validate and retain exact inputs, once per compiler base.
    /// # Errors
    /// Returns the ordinary catalog admission error.
    pub fn new(catalog: &DefinitionCatalog, ruleset: &Ruleset) -> Result<Self, ArtifactError> {
        validate_admissible_catalog(
            catalog,
            ruleset,
            CatalogRulesTextPolicy::AllowSyntheticOverlay,
        )?;
        Ok(Self::retain(catalog, ruleset))
    }

    /// Retain the loader's admission for the exact immutable compiler base.
    #[must_use]
    pub fn from_validated_artifact(artifact: &ValidatedCardPackArtifact) -> Self {
        let pack = artifact.pack();
        Self::retain(&pack.catalog, &pack.ruleset)
    }

    fn retain(catalog: &DefinitionCatalog, ruleset: &Ruleset) -> Self {
        Self(Arc::new(Inputs {
            catalog: catalog.clone(),
            ruleset: ruleset.clone(),
        }))
    }

    #[must_use]
    pub fn catalog(&self) -> &DefinitionCatalog {
        &self.0.catalog
    }

    #[must_use]
    pub fn ruleset(&self) -> &Ruleset {
        &self.0.ruleset
    }

    /// Validate an extension with unchanged prefix meanings and verifier inputs.
    /// Arbitrary edits, relinks, or additions to old ability owners fall back to
    /// full validation. All indexes, references, owner lists, dungeons and global
    /// face/token constraints are still checked against the complete child.
    /// # Errors
    /// Returns the same first failure as ordinary catalog admission.
    pub fn validate_extension(
        &self,
        catalog: &DefinitionCatalog,
        ruleset: &Ruleset,
        policy: CatalogRulesTextPolicy,
    ) -> Result<(), ArtifactError> {
        // Only the extension of a release with reserved IDs keeps gaps.
        if !catalog.has_dense_tables() && self.catalog().has_dense_tables() {
            return Err(ArtifactError::InvalidReference);
        }
        if !self.can_extend(catalog, ruleset) {
            return validate_admissible_catalog(catalog, ruleset, policy);
        }
        super::catalog::validate_catalog(catalog)?;
        catalog
            .validate_indexes()
            .map_err(|_| ArtifactError::InvalidReference)?;
        crate::dungeon_catalog::validate(catalog).map_err(|_| ArtifactError::InvalidReference)?;
        catalog
            .validate_ability_owners()
            .map_err(|_| ArtifactError::InvalidReference)?;
        crate::validate::ability_shapes_from(catalog, self.catalog().abilities.len())?;
        if policy == CatalogRulesTextPolicy::RequireComplete {
            crate::validate_rules_text_coverage(catalog)?;
        }
        ruleset.require_capabilities(&catalog.required_capabilities())?;
        for program in catalog.programs.iter().skip(self.catalog().programs.len()) {
            ruleset.verify(program)?;
            super::validate_selection_names(catalog, &program.operations)?;
        }
        Ok(())
    }

    fn can_extend(&self, catalog: &DefinitionCatalog, ruleset: &Ruleset) -> bool {
        let parent = self.catalog();
        let verifier = self.ruleset();
        ruleset.version() == verifier.version()
            && ruleset.native_registry() == verifier.native_registry()
            && ruleset.capabilities().is_superset(verifier.capabilities())
            && catalog.extends_without_relinking(parent)
            // Shape validation consults linked/granted siblings by owner. New
            // siblings on old owners can invalidate an already admitted group.
            && catalog.abilities.iter().skip(parent.abilities.len()).all(|ability| match ability.owner {
                AbilityOwner::Face(id) => id.index() as usize >= parent.faces.index_extent(),
                AbilityOwner::Token(id) => id.index() as usize >= parent.tokens.index_extent(),
            })
    }
}
