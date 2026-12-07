//! Focused catalogs from the pinned live parser for engine regression tests.
use super::super::pack_error;
use super::*;
use vizier_content_magic::{
    CardCompilerInput, CatalogRulesTextPolicy, compile_catalog, compile_inputs, default_ruleset,
};

impl CasePackCompiler {
    pub(crate) fn for_oracle_sources(json_lines: &str) -> Result<Self, ComplianceError> {
        static BASIC_LANDS: OnceLock<Result<Vec<CardSource>, ComplianceError>> = OnceLock::new();
        let mut sources = json_lines
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                serde_json::from_str::<CardSource>(line).map_err(|error| pack_error(&error))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let basic_lands = BASIC_LANDS
            .get_or_init(|| {
                Ok(base_sources()?
                    .into_iter()
                    .filter(|source| FIXTURE_BASIC_LANDS.contains(&source.name.as_str()))
                    .collect())
            })
            .as_ref()
            .map_err(|error| ComplianceError::fault(error.to_string()))?;
        sources.extend(basic_lands.iter().cloned());
        Self::for_oracle_records(sources)
    }

    pub(crate) fn for_oracle_records(sources: Vec<CardSource>) -> Result<Self, ComplianceError> {
        let ruleset = default_ruleset().map_err(|error| pack_error(&error))?;
        let inputs = sources.into_iter().map(CardCompilerInput::Oracle).collect();
        let cards = compile_inputs(inputs, &ruleset).map_err(|error| pack_error(&error))?;
        let compiled = compile_catalog(
            &ruleset,
            cards,
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .map_err(|error| pack_error(&error))?;
        let pack = CardPack::from_compiled_catalog(
            compiled.catalog,
            compiled.ruleset,
            compiled.canonical_hash,
        )
        .map_err(|error| pack_error(&error))?;
        Ok(Self(Arc::new(Mutex::new(OraclePackCompiler::focused(
            pack,
        )))))
    }
}
