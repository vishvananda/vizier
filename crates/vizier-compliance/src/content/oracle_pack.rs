//! Fixture overlays for an explicitly supplied compiled Oracle pack.

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::Path;

use vizier_content_magic::{
    AdmittedCatalog, ArtifactError, CardCompilerInput, CardSource, CatalogCompiler, CompiledCard,
    OracleGrammarSnapshot, compile_inputs, content_parts::load_pack_with_reports,
    meld_source_names,
};
use vizier_core::{CanonicalHasher, Hash256};
use vizier_magic::CardPack;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    candidate_sources, fixture_base_lines, local_card_input, pack_error, read_base_sources,
};
use crate::ComplianceError;

pub(crate) struct OraclePackCompiler {
    base: CardPack,
    admitted_base: OnceCell<Result<AdmittedCatalog, ArtifactError>>,
    fixture_sources: Option<Vec<CardSource>>,
    recent_overlay: Option<(Hash256, CardPack)>,
}

impl OraclePackCompiler {
    /// Admits the pack at `path`: a single artifact or a release directory.
    pub(crate) fn new(path: &Path) -> Result<Self, ComplianceError> {
        let artifact = load_pack_with_reports(path).map_err(|error| pack_error(&error))?;
        let pack = artifact.pack();
        if pack.manifest.compiler_hash != OracleGrammarSnapshot::compiler_hash()
            || !vizier_content_magic::contains_only_official_and_embedded_definitions(&pack.catalog)
        {
            return Err(ComplianceError::invalid(
                "cardpack must come from this adapter's pinned published Oracle Grammar export",
            ));
        }
        let admitted = AdmittedCatalog::from_validated_artifact(&artifact);
        let (base, _, _) =
            CardPack::from_validated_artifact(artifact).map_err(|error| pack_error(&error))?;
        Ok(Self {
            admitted_base: OnceCell::from(Ok(admitted)),
            ..Self::with_base(base, None)
        })
    }

    #[cfg(test)]
    pub(super) fn focused(base: CardPack) -> Self {
        Self::with_base(base, Some(Vec::new()))
    }

    #[cfg(test)]
    pub(super) fn set_fixture_sources(&mut self, sources: Vec<CardSource>) {
        self.fixture_sources = Some(sources);
    }

    fn with_base(base: CardPack, fixture_sources: Option<Vec<CardSource>>) -> Self {
        Self {
            base,
            admitted_base: OnceCell::new(),
            fixture_sources,
            recent_overlay: None,
        }
    }

    pub(crate) fn compile(
        &mut self,
        definitions: &[proto::LocalDefinition],
        overlay_hash: &[u8],
        candidate_names: &[String],
    ) -> Result<CardPack, ComplianceError> {
        let named = self.named_sources(candidate_names)?;
        self.compile_selected(definitions, overlay_hash, named)
    }

    /// A test's scoped catalog can be extended with the printed cards that its
    /// current corpus fixture actually uses. It retains its original seed pack.
    #[cfg(test)]
    pub(super) fn compile_fixture(
        &mut self,
        input: &proto::ComplianceInput,
        reference_names: &[String],
    ) -> Result<CardPack, ComplianceError> {
        use std::sync::OnceLock;

        static SOURCES: OnceLock<Result<Vec<CardSource>, String>> = OnceLock::new();
        let mut named = self.named_sources(reference_names)?;
        let missing = self
            .missing_sources(reference_names)
            .into_iter()
            .filter(|reference| {
                !named
                    .iter()
                    .any(|source| match reference.strip_prefix("oracle:") {
                        Some(id) => source.oracle_id == id,
                        None => source.name == *reference,
                    })
            })
            .collect::<BTreeSet<_>>();
        if !missing.is_empty() {
            let published = SOURCES
                .get_or_init(|| named_fixture_sources().map_err(|error| error.to_string()))
                .as_ref()
                .map_err(ComplianceError::invalid)?;
            for source in self.select_sources(published, &missing) {
                if !named
                    .iter()
                    .any(|existing| existing.oracle_id == source.oracle_id)
                {
                    named.push(source);
                }
            }
        }
        self.compile_selected(&input.definitions, &input.overlay_hash, named)
    }

    fn compile_selected(
        &mut self,
        definitions: &[proto::LocalDefinition],
        overlay_hash: &[u8],
        named: Vec<CardSource>,
    ) -> Result<CardPack, ComplianceError> {
        if definitions.is_empty() && named.is_empty() {
            return Ok(self.base.clone());
        }
        let overlay_hash = content_hash(definitions, overlay_hash, &named)?;
        if let Some((hash, pack)) = &self.recent_overlay
            && *hash == overlay_hash
        {
            return Ok(pack.clone());
        }
        let local = definitions
            .iter()
            .map(local_card_input)
            .collect::<Result<Vec<_>, _>>()?;
        let inputs = named
            .into_iter()
            .map(CardCompilerInput::Oracle)
            .chain(local)
            .collect();
        let mut cards =
            compile_inputs(inputs, self.base.ruleset()).map_err(|error| pack_error(&error))?;
        cards.extend(self.named_token_sources(&cards)?);
        let pack = compile_overlay(&self.base, &self.admitted_base, cards, overlay_hash)?;
        self.recent_overlay = Some((overlay_hash, pack.clone()));
        Ok(pack)
    }

    /// The cards of the base that a new card names for its token (rule
    /// 111.11): the base holds their rows, but not their sources.
    fn named_token_sources(
        &mut self,
        cards: &[CompiledCard],
    ) -> Result<Vec<CompiledCard>, ComplianceError> {
        let wanted = cards
            .iter()
            .flat_map(CompiledCard::named_token_dependencies)
            .filter(|name| self.base.id_for_name(name).is_some())
            .collect::<BTreeSet<_>>();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let inputs = self
            .fixture_sources()?
            .iter()
            .filter(|source| wanted.contains(source.name.as_str()))
            .cloned()
            .map(CardCompilerInput::Oracle)
            .collect();
        compile_inputs(inputs, self.base.ruleset()).map_err(|error| pack_error(&error))
    }

    fn fixture_sources(&mut self) -> Result<&[CardSource], ComplianceError> {
        if self.fixture_sources.is_none() {
            self.fixture_sources = Some(named_fixture_sources()?);
        }
        Ok(self
            .fixture_sources
            .as_deref()
            .expect("initialized fixture sources"))
    }

    fn named_sources(&mut self, names: &[String]) -> Result<Vec<CardSource>, ComplianceError> {
        let missing = self.missing_sources(names);
        if missing.is_empty() {
            return Ok(Vec::new());
        }
        self.fixture_sources()?;
        Ok(self.select_sources(
            self.fixture_sources
                .as_deref()
                .expect("initialized fixture sources"),
            &missing,
        ))
    }

    fn missing_sources(&self, names: &[String]) -> BTreeSet<String> {
        names
            .iter()
            .filter(|name| match name.strip_prefix("oracle:") {
                Some(id) => self.base.id_for_oracle(id).is_none(),
                None => self.base.id_for_name(name).is_none(),
            })
            .cloned()
            .collect()
    }

    fn select_sources(
        &self,
        fixture_sources: &[CardSource],
        missing: &BTreeSet<String>,
    ) -> Vec<CardSource> {
        let matches = reference_filter(fixture_sources, missing);
        fixture_sources
            .iter()
            .filter(|source| matches(source))
            .filter(|source| self.base.id_for_oracle(&source.oracle_id).is_none())
            .cloned()
            .collect()
    }
}

pub(super) fn reference_filter(
    sources: &[CardSource],
    references: &BTreeSet<String>,
) -> impl Fn(&CardSource) -> bool + use<> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for reference in references {
        if let Some(id) = reference.strip_prefix("oracle:") {
            ids.insert(id.to_owned());
        } else {
            names.insert(reference.clone());
        }
    }
    names.extend(
        sources
            .iter()
            .filter(|source| {
                (source.layout == "meld" || !source.all_parts.is_empty())
                    && ids.contains(&source.oracle_id)
            })
            .map(|source| source.name.clone()),
    );
    // A card that can specialize needs its five specialized versions in the
    // same catalog (rule 701.47); a version alone needs neither the base card
    // nor the other versions.
    let mut specialize_versions = Vec::new();
    for source in sources {
        if (ids.contains(&source.oracle_id) || names.contains(&source.name))
            && source
                .keywords
                .iter()
                .any(|keyword| keyword == "Specialize")
        {
            for part in &source.all_parts {
                if part.component == "combo_piece" {
                    specialize_versions.push(part.name.clone());
                }
            }
        }
    }
    names.extend(specialize_versions);
    let selected = meld_source_names(sources, &names);
    move |source| selected.contains(&source.name) || ids.contains(&source.oracle_id)
}

fn named_fixture_sources() -> Result<Vec<CardSource>, ComplianceError> {
    let mut sources = candidate_sources()?;
    for source in read_base_sources(fixture_base_lines())? {
        sources.insert(source.name.clone(), source);
    }
    Ok(sources.into_values().collect())
}

fn content_hash(
    definitions: &[proto::LocalDefinition],
    hash: &[u8],
    named: &[CardSource],
) -> Result<Hash256, ComplianceError> {
    let local = if definitions.is_empty() {
        None
    } else {
        Some(Hash256(hash.try_into().map_err(|_| {
            ComplianceError::invalid("local definition hash is not SHA-256")
        })?))
    };
    if let Some(local) = local
        && named.is_empty()
    {
        return Ok(local);
    }
    let mut combined = CanonicalHasher::new(b"vizier-oracle-fixture-candidates-v1");
    combined.bool(local.is_some());
    if let Some(local) = local {
        combined.hash(local);
    }
    for source in named {
        combined.bytes(&serde_json::to_vec(source).map_err(|error| pack_error(&error))?);
    }
    Ok(combined.finish())
}

fn compile_overlay(
    base: &CardPack,
    admitted_base: &OnceCell<Result<AdmittedCatalog, ArtifactError>>,
    cards: Vec<CompiledCard>,
    overlay_hash: Hash256,
) -> Result<CardPack, ComplianceError> {
    let execution_hash =
        CatalogCompiler::overlay_canonical_hash(base.canonical_hash(), overlay_hash);
    // Each distinct overlay sees the same immutable parent. The append still
    // validates the child and checks that all reused program inputs agree.
    let admitted = admitted_base
        .get_or_init(|| AdmittedCatalog::new(base.catalog(), base.ruleset()))
        .as_ref()
        .map_err(pack_error)?;
    let compiled = CatalogCompiler::append_compiled_execution(admitted, cards, execution_hash)
        .map_err(|error| pack_error(&error))?;
    CardPack::from_compiled_catalog_extending(
        base,
        compiled.catalog,
        compiled.ruleset,
        compiled.canonical_hash,
    )
    .map_err(|error| pack_error(&error))
}

#[cfg(test)]
#[path = "oracle_pack_tests.rs"]
mod tests;
