use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use vizier_content_magic::CardSource;
use vizier_magic::CardPack;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::oracle_pack::{OraclePackCompiler, reference_filter};
use super::{base_sources, candidate_sources};
use crate::ComplianceError;
use vizier_content_magic::content_parts::supported_playtest_pack;

#[cfg(test)]
#[path = "pack_test_sources.rs"]
mod test_sources;

#[derive(Clone)]
pub(crate) struct CasePackCompiler(Arc<Mutex<OraclePackCompiler>>);

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FixturePackKey(Vec<u8>, Vec<String>);

pub(crate) const FIXTURE_BASIC_LANDS: [&str; 5] =
    ["Plains", "Island", "Swamp", "Mountain", "Forest"];

impl CasePackCompiler {
    pub(crate) fn fixture_key(input: &proto::ComplianceInput) -> FixturePackKey {
        FixturePackKey(
            input.overlay_hash.clone(),
            crate::adapter::candidate_names(input),
        )
    }

    /// Keep focused engine counterexamples independent of unrelated published cards.
    pub(crate) fn for_named_cards(names: &[&str]) -> Result<Self, ComplianceError> {
        Self::for_named_cards_with_sources(names, &[])
    }

    /// A focused foundation can supply canonical Oracle records before publication
    /// includes them in the generated candidate catalog.
    pub(crate) fn for_named_cards_with_sources(
        names: &[&str],
        additional: &[CardSource],
    ) -> Result<Self, ComplianceError> {
        let fixtures = focused_fixture_sources()?;
        let meld_sources = fixtures
            .meld
            .iter()
            .chain(additional.iter().filter(|source| source.layout == "meld"))
            .cloned()
            .collect::<Vec<_>>();
        let requested = names.iter().map(|name| (*name).to_owned()).collect();
        let matches = reference_filter(&meld_sources, &requested);
        let sources = fixtures
            .all
            .iter()
            .chain(additional)
            .filter(|source| matches(source))
            .cloned()
            .map(|source| (source.oracle_id.clone(), source))
            .collect::<BTreeMap<_, _>>();
        Self::for_oracle_records(sources.into_values().collect())
    }

    pub(crate) fn new() -> Result<Self, ComplianceError> {
        static BASE: Mutex<Option<CasePackCompiler>> = Mutex::new(None);
        let mut base = BASE.lock().expect("fixture compiler initialization");
        let compiler = match base.as_ref() {
            Some(compiler) => compiler,
            None => base.insert(Self(Arc::new(Mutex::new(OraclePackCompiler::new(
                &supported_playtest_pack(),
            )?)))),
        };
        Ok(compiler.clone())
    }

    pub(crate) fn compile(
        &self,
        definitions: &[proto::LocalDefinition],
    ) -> Result<CardPack, ComplianceError> {
        self.compile_with_overlay_hash(definitions, &crate::parse::hash_definitions(definitions))
    }

    pub(crate) fn compile_fixture(
        &self,
        input: &proto::ComplianceInput,
    ) -> Result<CardPack, ComplianceError> {
        self.compile_fixture_with_candidates(input, &[])
    }

    pub(crate) fn compile_fixture_with_candidates(
        &self,
        input: &proto::ComplianceInput,
        names: &[String],
    ) -> Result<CardPack, ComplianceError> {
        let mut references = crate::adapter::candidate_names(input);
        references.extend_from_slice(names);
        if input
            .header
            .as_ref()
            .is_some_and(|header| header.default_profile == crate::DEFAULT_PROFILE)
        {
            // Elaboration may place a named mana source while filling an isolated action's defaults.
            references.extend(FIXTURE_BASIC_LANDS.map(str::to_owned));
        }
        self.0
            .lock()
            .expect("fixture compiler")
            .compile_fixture(input, &references)
    }

    pub(crate) fn compile_with_overlay_hash(
        &self,
        definitions: &[proto::LocalDefinition],
        overlay_hash: &[u8],
    ) -> Result<CardPack, ComplianceError> {
        self.compile_with_candidate_names(definitions, overlay_hash, &[])
    }

    pub(crate) fn compile_with_candidate_names(
        &self,
        definitions: &[proto::LocalDefinition],
        overlay_hash: &[u8],
        names: &[String],
    ) -> Result<CardPack, ComplianceError> {
        self.0
            .lock()
            .expect("fixture compiler")
            .compile(definitions, overlay_hash, names)
    }
}

struct FocusedFixtureSources {
    all: Vec<CardSource>,
    meld: Vec<CardSource>,
}

fn focused_fixture_sources() -> Result<&'static FocusedFixtureSources, ComplianceError> {
    static SOURCES: OnceLock<Result<FocusedFixtureSources, ComplianceError>> = OnceLock::new();
    SOURCES
        .get_or_init(|| {
            let all = base_sources()?
                .into_iter()
                .chain(candidate_sources()?.into_values())
                .collect::<Vec<_>>();
            let meld = all
                .iter()
                .filter(|source| source.layout == "meld")
                .cloned()
                .collect();
            Ok(FocusedFixtureSources { all, meld })
        })
        .as_ref()
        .map_err(|error| ComplianceError::fault(error.to_string()))
}

/// Admits the published fixture base and any local-definition overlay.
///
/// # Errors
///
/// Returns a typed fixture error when a local definition cannot enter the
/// source compiler, linker, ruleset, or catalog.
pub(crate) fn compile_case_pack(
    definitions: &[proto::LocalDefinition],
) -> Result<CardPack, ComplianceError> {
    CasePackCompiler::new()?.compile(definitions)
}

/// Check authored definitions against the engine's rules and a small base.
/// Parser tests need the overlay compiler without scanning the published set.
pub(crate) fn compile_local_definitions(
    definitions: &[proto::LocalDefinition],
) -> Result<CardPack, ComplianceError> {
    static BASE: OnceLock<Result<CasePackCompiler, ComplianceError>> = OnceLock::new();
    BASE.get_or_init(|| CasePackCompiler::for_named_cards(&FIXTURE_BASIC_LANDS))
        .as_ref()
        .map_err(|error| ComplianceError::fault(error.to_string()))?
        .compile(definitions)
}

pub(crate) fn compile_fixture_pack(
    input: &proto::ComplianceInput,
) -> Result<CardPack, ComplianceError> {
    CasePackCompiler::new()?.compile_fixture(input)
}

mod tests {
    use super::*;

    #[test]
    fn empty_overlays_reuse_the_admitted_base_catalog() {
        let compiler = CasePackCompiler::new().unwrap();
        let independent = CasePackCompiler::new().unwrap();
        let cold = OraclePackCompiler::new(&supported_playtest_pack())
            .unwrap()
            .compile(&[], &[], &[])
            .unwrap();
        let first = compiler.compile(&[]).unwrap();
        let second = independent.compile_with_overlay_hash(&[], &[0; 3]).unwrap();
        assert!(std::ptr::eq(first.catalog(), second.catalog()));
        assert_eq!(first.canonical_hash(), cold.canonical_hash());
        assert_eq!(first.ruleset().hash(), cold.ruleset().hash());
        assert_eq!(first.canonical_hash(), second.canonical_hash());
    }

    #[test]
    fn named_base_cards_reuse_the_admitted_catalog() {
        let compiler = CasePackCompiler::new().unwrap();
        let base = compiler.compile(&[]).unwrap();
        assert!(base.id_for_name("Forest").is_some());
        let pack = compiler
            .compile_with_candidate_names(&[], &[0; 3], &["Forest".to_owned()])
            .unwrap();
        assert!(std::ptr::eq(pack.catalog(), base.catalog()));
        assert_eq!(pack.canonical_hash(), base.canonical_hash());
        assert_eq!(pack.ruleset().hash(), base.ruleset().hash());
    }

    #[test]
    fn focused_pack_admits_only_the_parsed_fixtures_card_dependencies() {
        let compiler = CasePackCompiler::for_named_cards(&["Mountain"]).unwrap();
        let base = compiler.compile(&[]).unwrap();
        let id = "32c10a3e-85b0-49af-9b23-81d0b7e407df";
        let mut input = proto::ComplianceInput::default();
        for kind in [
            proto::definition_ref::Kind::OracleName("Balduvian Bears".to_owned()),
            proto::definition_ref::Kind::OracleId(id.to_owned()),
        ] {
            input.state = Some(proto::StateDescriptor {
                objects: vec![proto::ObjectDescriptor {
                    definition: Some(proto::DefinitionRef { kind: Some(kind) }),
                    ..Default::default()
                }],
                ..Default::default()
            });
            let pack = compiler.compile_fixture(&input).unwrap();
            assert!(pack.id_for_oracle(id).is_some());
            assert!(pack.id_for_name("Mountain").is_some());
            assert!(pack.id_for_name("Lightning Bolt").is_none());
            assert!(pack.catalog().extends_without_relinking(base.catalog()));
        }
        assert!(compiler.compile(&[]).unwrap().id_for_oracle(id).is_none());
    }

    #[test]
    fn foundation_exemplars_are_available_before_publication() {
        for source in [
            super::super::foundation_exemplars::CHOOSE_ONE_OR_MORE_EXEMPLARS,
            super::super::foundation_exemplars::JOB_SELECT_EXEMPLARS,
        ] {
            let source: CardSource = serde_json::from_str(source.trim()).unwrap();
            let compiler = CasePackCompiler::for_named_cards(&[source.name.as_str()]).unwrap();
            let pack = compiler.compile(&[]).unwrap();
            assert!(pack.id_for_oracle(&source.oracle_id).is_some());
            assert!(pack.id_for_name(&source.name).is_some());
        }
        let compiler = CasePackCompiler::new().unwrap();
        let base = compiler.compile(&[]).unwrap();
        for line in super::super::foundation_exemplars::EVOLVE_FOUNDATION_EXEMPLARS
            .lines()
            .chain(super::super::foundation_exemplars::LAND_COUNT_FOUNDATION_EXEMPLARS.lines())
            .chain(super::super::foundation_exemplars::BOLSTER_FOUNDATION_EXEMPLARS.lines())
            .chain(super::super::foundation_exemplars::CRAFT_FOUNDATION_EXEMPLARS.lines())
        {
            let source: CardSource = serde_json::from_str(line).unwrap();
            let pack = compiler
                .compile_with_candidate_names(&[], &[0; 3], std::slice::from_ref(&source.name))
                .unwrap();
            assert!(pack.id_for_oracle(&source.oracle_id).is_some());
            assert!(pack.id_for_name(&source.name).is_some());
            assert!(pack.catalog().extends_without_relinking(base.catalog()));
        }
    }

    #[test]
    fn named_candidates_extend_the_admitted_base_without_relinking_it() {
        let scoped = CasePackCompiler::for_named_cards(&["Forest"]).unwrap();
        let base = scoped.compile(&[]).unwrap();
        let source: CardSource = serde_json::from_str(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000bc01","name":"Generic Append Subject","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":""}"#,
        ).unwrap();
        let name = source.name.clone();
        scoped
            .0
            .lock()
            .unwrap()
            .set_fixture_sources(vec![source.clone()]);
        let pack = scoped
            .compile_with_candidate_names(&[], &[0; 3], std::slice::from_ref(&name))
            .unwrap();
        assert!(pack.id_for_name(&name).is_some());
        assert!(pack.catalog().extends_without_relinking(base.catalog()));

        let relinked =
            CasePackCompiler::for_named_cards_with_sources(&["Forest", &name], &[source])
                .unwrap()
                .compile(&[])
                .unwrap();
        assert_eq!(pack.ruleset().hash(), relinked.ruleset().hash());
        assert_ne!(pack.canonical_hash(), base.canonical_hash());
    }
}

mod base_admission_tests {
    #[test]
    fn all_fixture_base_resolutions_have_runtime_staging() {
        crate::CasePackCompiler::new()
            .unwrap()
            .compile(&[])
            .expect("every fixture base resolution has an admitted staging owner");
    }
}
