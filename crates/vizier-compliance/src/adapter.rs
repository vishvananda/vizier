use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::path::Path;

use serde::Serialize;
use vizier_content_magic::content_parts::supported_playtest_pack;
use vizier_magic::CardPack;
use vizier_protocol::vizier::test::compliance::v1 as proto;

#[cfg(test)]
use crate::CasePackCompiler;
use crate::content::match_pack::MatchPackCompiler;
use crate::content::oracle_pack::OraclePackCompiler;
use crate::{
    COMPLIANCE_LANGUAGE_VERSION, CaseCategory, ComplianceError, ComplianceErrorKind,
    DEFAULT_PROFILE, ExecutionPath, ORACLE_RELEASE, RULES_RELEASE, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_input, serialize_observation,
};

pub use vizier_compliance_core::batch::{AdapterResult, MAXIMUM_HEADER_BYTES, MAXIMUM_INPUT_BYTES};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AdapterCapabilities {
    protocol: u32,
    grammar_versions: Vec<u32>,
    default_profiles: Vec<&'static str>,
    rules_release: &'static str,
    oracle_release: &'static str,
    capabilities: Vec<&'static str>,
    batch: bool,
    engine: &'static str,
}

const PAIRED_ENVELOPE_BYTES: usize = b"player-view\n".len();

#[cfg(test)]
struct PackCache {
    compiler: CasePackCompiler,
    recent_overlay: Option<(crate::content::FixturePackKey, CardPack)>,
}

#[cfg(test)]
impl PackCache {
    fn compile(&mut self, input: &proto::ComplianceInput) -> Result<CardPack, ComplianceError> {
        let key = CasePackCompiler::fixture_key(input);
        if let Some((cached_key, pack)) = &self.recent_overlay
            && *cached_key == key
        {
            return Ok(pack.clone());
        }
        let pack = self.compiler.compile_fixture(input)?;
        self.recent_overlay = Some((key, pack.clone()));
        Ok(pack)
    }
}

#[must_use]
pub fn capabilities() -> AdapterCapabilities {
    AdapterCapabilities {
        protocol: 2,
        grammar_versions: vec![COMPLIANCE_LANGUAGE_VERSION, 5],
        default_profiles: vec![DEFAULT_PROFILE],
        rules_release: RULES_RELEASE,
        oracle_release: ORACLE_RELEASE,
        capabilities: vec![
            "fixture_v1",
            "oracle_id_v1",
            "oracle_id_outside_game_v1",
            "local_card_overlay_v1",
            "complete_observation_v1",
            "observation_text_v1",
            "production_replay_v1",
            "paired_boundaries_v1",
        ],
        batch: true,
        engine: "vizier-compliance-adapter",
    }
}

#[must_use]
pub fn execute_source(source: &[u8], name: &str) -> AdapterResult {
    execute_source_with_path(source, name, ExecutionPath::Native)
}

/// Select a recipient boundary explicitly; there is no native fallback.
#[must_use]
pub fn execute_source_with_path(source: &[u8], name: &str, path: ExecutionPath) -> AdapterResult {
    execute_source_in_oracle_pack(source, name, path, &supported_playtest_pack())
}

/// Check the published compiler pin and native admission before running cases.
///
/// # Errors
/// Returns a typed error for a mismatched or invalid pack.
pub fn check_published_oracle_pack(pack: &Path) -> Result<(), ComplianceError> {
    OraclePackCompiler::new(pack).map(drop)
}

/// Execute an existing case against a published-format pack. Oracle text in
/// local definitions is compiled with the pinned grammar.
#[must_use]
pub fn execute_source_in_oracle_pack(
    source: &[u8],
    name: &str,
    path: ExecutionPath,
    pack: &Path,
) -> AdapterResult {
    adapter_result((|| {
        let source = bounded_source(source)?;
        let parsed = parse_input(source, name)?;
        let names = candidate_names(&parsed);
        let pack = OraclePackCompiler::new(pack)?.compile(
            &parsed.definitions,
            &parsed.overlay_hash,
            &names,
        )?;
        execute_input(parsed, pack, path)
    })())
}

/// Execute a case on the pack that a real match of its cards loads, in place
/// of the whole pack.
#[must_use]
pub fn execute_source_in_match_pack(
    source: &[u8],
    name: &str,
    path: ExecutionPath,
    pack: &Path,
) -> AdapterResult {
    adapter_result((|| {
        let source = bounded_source(source)?;
        let parsed = parse_input(source, name)?;
        OraclePackCompiler::new(pack)?;
        let pack = MatchPackCompiler::new(pack)?.compile(&parsed)?;
        execute_input(parsed, pack, path)
    })())
}

fn adapter_result(result: Result<AdapterResult, ComplianceError>) -> AdapterResult {
    match result {
        Ok(result) => result,
        Err(error) => AdapterResult {
            code: error_code(error.kind()),
            output: error.to_string().into_bytes(),
        },
    }
}

/// Share a fixture compiler for regression tests.
#[cfg(test)]
pub(crate) fn fixture_session() -> impl FnMut(&[u8], &str) -> AdapterResult {
    let mut execute = fixture_session_with_path();
    move |source, name| execute(source, name, ExecutionPath::Native)
}

/// Share immutable compiled content between boundaries; every call still
/// builds and executes a fresh fixture through the explicitly selected path.
#[cfg(test)]
pub(crate) fn fixture_session_with_path() -> impl FnMut(&[u8], &str, ExecutionPath) -> AdapterResult
{
    let mut packs = PackCache {
        compiler: CasePackCompiler::new().expect("published fixture pack"),
        recent_overlay: None,
    };
    move |source, name, path| adapter_result(execute_source_cached(source, name, &mut packs, path))
}

/// Compile only the Oracle cards named by a focused fixture set. Execution
/// still uses the production parser, compiler, admission and both boundaries.
#[cfg(test)]
pub(crate) fn fixture_session_for_sources(
    sources: &[&[u8]],
) -> Result<impl FnMut(&[u8], &str, ExecutionPath) -> AdapterResult + use<>, ComplianceError> {
    fixture_session_for_sources_with_oracle(sources, &[])
}

#[cfg(test)]
pub(crate) fn fixture_session_for_sources_with_oracle(
    sources: &[&[u8]],
    oracle: &[vizier_content_magic::CardSource],
) -> Result<impl FnMut(&[u8], &str, ExecutionPath) -> AdapterResult + use<>, ComplianceError> {
    let mut names = BTreeSet::new();
    for source in sources {
        let source = std::str::from_utf8(source)
            .map_err(|error| ComplianceError::invalid(format!("case is not UTF-8: {error}")))?;
        if let Ok(parsed) = parse_input(source, "fixture catalog") {
            names.extend(candidate_names(&parsed));
        }
    }
    // Isolated-action defaults can introduce basic lands during elaboration.
    names.extend(crate::content::FIXTURE_BASIC_LANDS.map(str::to_owned));
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let mut packs = PackCache {
        compiler: CasePackCompiler::for_named_cards_with_sources(&names, oracle)?,
        recent_overlay: None,
    };
    Ok(move |source: &[u8], name: &str, path: ExecutionPath| {
        execute_source_cached(source, name, &mut packs, path).unwrap_or_else(|error| {
            AdapterResult {
                code: error_code(error.kind()),
                output: error.to_string().into_bytes(),
            }
        })
    })
}

#[cfg(test)]
fn execute_source_cached(
    source: &[u8],
    name: &str,
    packs: &mut PackCache,
    path: ExecutionPath,
) -> Result<AdapterResult, ComplianceError> {
    let source = bounded_source(source)?;
    let parsed = parse_input(source, name)?;
    let pack = packs.compile(&parsed)?;
    execute_input(parsed, pack, path)
}

fn bounded_source(source: &[u8]) -> Result<&str, ComplianceError> {
    if source.len() > MAXIMUM_INPUT_BYTES {
        return Err(ComplianceError::invalid(
            "case exceeds the input byte limit",
        ));
    }
    std::str::from_utf8(source)
        .map_err(|error| ComplianceError::invalid(format!("case is not UTF-8: {error}")))
}

fn execute_input(
    parsed: vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
    pack: CardPack,
    path: ExecutionPath,
) -> Result<AdapterResult, ComplianceError> {
    let input = elaborate_input(parsed, &pack)?;
    let fixture = build_fixture(&input, pack)?;
    let executed = execute_fixture_with_path(fixture, &input, path)?;
    match executed.report.category {
        CaseCategory::Illegal => Ok(AdapterResult {
            code: 1,
            output: executed
                .report
                .diagnostic
                .unwrap_or_else(|| "game action was rejected".to_owned())
                .into_bytes(),
        }),
        CaseCategory::Legal => {
            let observation = observe(&executed, &input)?;
            Ok(AdapterResult {
                code: 0,
                output: serialize_observation(&observation)?.into_bytes(),
            })
        }
    }
}

fn card_definitions(input: &proto::ComplianceInput) -> impl Iterator<Item = &proto::DefinitionRef> {
    let states = input.state.iter();
    let players = states.clone().flat_map(|state| &state.players);
    let outside_game = players
        .clone()
        .flat_map(|player| &player.outside_game_definitions);
    let companions = players.filter_map(|player| player.companion_definition.as_ref());
    let objects = states
        .flat_map(|state| &state.objects)
        .filter_map(|object| object.definition.as_ref());
    let spells = input.actions.iter().filter_map(|action| {
        let Some(proto::action::Kind::Cast(cast)) = &action.kind else {
            return None;
        };
        match &cast.source.as_ref()?.kind {
            Some(proto::object_source_ref::Kind::Definition(definition)) => Some(definition),
            Some(proto::object_source_ref::Kind::Object(_)) | None => None,
        }
    });
    outside_game.chain(companions).chain(objects).chain(spells)
}

pub(crate) fn candidate_names(input: &proto::ComplianceInput) -> Vec<String> {
    let mut references = card_definitions(input)
        .filter_map(|definition| match &definition.kind {
            Some(proto::definition_ref::Kind::OracleId(id)) => Some(format!("oracle:{id}")),
            Some(proto::definition_ref::Kind::OracleName(name)) => Some(name.clone()),
            Some(
                proto::definition_ref::Kind::LocalAlias(_)
                | proto::definition_ref::Kind::PortableKey(_),
            )
            | None => None,
        })
        .collect::<BTreeSet<_>>();
    for player in input.state.iter().flat_map(|state| &state.players) {
        references.extend(player.outside_game.iter().chain(&player.companion).cloned());
    }
    references.into_iter().collect()
}

/// Expands one source fixture to a complete typed `ComplianceInput` document.
///
/// # Errors
///
/// Returns a typed parse, content, or elaboration error.
pub fn expand_source(source: &[u8], name: &str) -> Result<Vec<u8>, ComplianceError> {
    expand_source_in_oracle_pack(source, name, &supported_playtest_pack())
}

/// Expands a fixture using the same published catalog and overlays as execution.
///
/// # Errors
/// Returns a typed parse, content, or elaboration error.
pub fn expand_source_in_oracle_pack(
    source: &[u8],
    name: &str,
    pack: &Path,
) -> Result<Vec<u8>, ComplianceError> {
    let source = bounded_source(source)?;
    let parsed = parse_input(source, name)?;
    let pack = OraclePackCompiler::new(pack)?.compile(
        &parsed.definitions,
        &parsed.overlay_hash,
        &candidate_names(&parsed),
    )?;
    let input = elaborate_input(parsed, &pack)?;
    Ok(serialize_input(&input)?.into_bytes())
}

/// Lists stable structured ability references for one canonical card name.
///
/// # Errors
///
/// Returns an invalid-input error when the card name is unknown.
pub fn ability_list(name: &str) -> Result<Vec<u8>, ComplianceError> {
    ability_list_in_oracle_pack(name, &supported_playtest_pack())
}

/// Lists stable ability references in the published catalog or a named overlay.
///
/// # Errors
/// Returns an error if the pack or candidate cannot be admitted.
pub fn ability_list_in_oracle_pack(name: &str, pack: &Path) -> Result<Vec<u8>, ComplianceError> {
    let pack = OraclePackCompiler::new(pack)?.compile(&[], &[], &[name.to_owned()])?;
    list_abilities(name, &pack)
}

fn list_abilities(name: &str, pack: &vizier_magic::CardPack) -> Result<Vec<u8>, ComplianceError> {
    let definition = pack
        .id_for_name(name)
        .ok_or_else(|| ComplianceError::invalid(format!("unknown canonical card name {name:?}")))?;
    let mut lines = pack
        .abilities(definition)
        .iter()
        .map(|ability| {
            let printed = ability
                .ordinal
                .checked_add(1)
                .ok_or_else(|| ComplianceError::fault("ability display ordinal overflow"))?;
            Ok(format!("printed {printed}"))
        })
        .collect::<Result<Vec<_>, ComplianceError>>()?;
    if pack.is_land(definition) {
        lines.extend(
            pack.produced_mana_kinds(definition)
                .into_iter()
                .map(|kind| format!("intrinsic basic_land_mana {}", mana_kind_name(kind))),
        );
    }
    lines.push(String::new());
    Ok(lines.join("\n").into_bytes())
}

const fn mana_kind_name(kind: vizier_magic::state::ManaKind) -> &'static str {
    match kind {
        vizier_magic::state::ManaKind::White => "white",
        vizier_magic::state::ManaKind::Blue => "blue",
        vizier_magic::state::ManaKind::Black => "black",
        vizier_magic::state::ManaKind::Red => "red",
        vizier_magic::state::ManaKind::Green => "green",
        vizier_magic::state::ManaKind::Colorless => "colorless",
    }
}

/// Serves framed compliance cases until clean end of input.
///
/// # Errors
///
/// Returns a typed I/O or protocol error for malformed or truncated frames.
pub fn run_batch<R, W>(reader: &mut R, writer: &mut W) -> Result<(), ComplianceError>
where
    R: BufRead,
    W: Write,
{
    run_batch_with_path(reader, writer, ExecutionPath::Native)
}

/// Serves the same corpus protocol through the selected recipient boundary.
/// # Errors
/// Rejects malformed frames and I/O errors, as `run_batch` does.
pub fn run_batch_with_path<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    path: ExecutionPath,
) -> Result<(), ComplianceError> {
    run_batch_in_oracle_pack(reader, writer, path, false, &supported_playtest_pack())
}

/// Execute explicitly selected boundaries in one worker, sharing only immutable
/// content. Each MTCB request retains its own result and process-CPU interval.
/// # Errors
/// Rejects malformed frames and I/O errors. Missing or unknown selectors yield
/// an invalid-input result, never an implicit native execution.
pub fn run_batch_paired<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
) -> Result<(), ComplianceError> {
    run_batch_in_oracle_pack(
        reader,
        writer,
        ExecutionPath::Native,
        true,
        &supported_playtest_pack(),
    )
}

/// Serve compliance cases using one admitted Oracle pack and a reusable grammar.
///
/// # Errors
/// Refuses invalid packs, malformed frames, and incompatible boundary options.
pub fn run_batch_in_oracle_pack<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    path: ExecutionPath,
    paired: bool,
    pack: &Path,
) -> Result<(), ComplianceError> {
    let mut packs = OraclePackCompiler::new(pack)?;
    serve_cases(reader, writer, path, paired, |parsed| {
        let names = candidate_names(parsed);
        packs.compile(&parsed.definitions, &parsed.overlay_hash, &names)
    })
}

/// [`run_batch_in_oracle_pack`] with a match pack for each case.
///
/// # Errors
/// Refuses invalid packs, malformed frames, and incompatible boundary options.
pub fn run_batch_in_match_pack<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    path: ExecutionPath,
    paired: bool,
    pack: &Path,
) -> Result<(), ComplianceError> {
    OraclePackCompiler::new(pack)?;
    let mut packs = MatchPackCompiler::new(pack)?;
    serve_cases(reader, writer, path, paired, |parsed| packs.compile(parsed))
}

fn serve_cases<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    path: ExecutionPath,
    paired: bool,
    mut compile: impl FnMut(&proto::ComplianceInput) -> Result<CardPack, ComplianceError>,
) -> Result<(), ComplianceError> {
    if paired && path != ExecutionPath::Native {
        return Err(ComplianceError::invalid(
            "paired boundaries require a native batch command",
        ));
    }
    let execute = |source: &[u8], path| {
        let source = bounded_source(source)?;
        let parsed = parse_input(source, "<batch>")?;
        let pack = compile(&parsed)?;
        execute_input(parsed, pack, path)
    };
    if paired {
        serve_batch_execution::<R, W, PAIRED_ENVELOPE_BYTES>(reader, writer, paired_source, execute)
    } else {
        serve_batch_execution::<R, W, 0>(reader, writer, |payload| Ok((path, payload)), execute)
    }
}

fn paired_source(payload: &[u8]) -> Result<(ExecutionPath, &[u8]), ComplianceError> {
    if let Some(source) = payload.strip_prefix(b"native\n") {
        Ok((ExecutionPath::Native, source))
    } else if let Some(source) = payload.strip_prefix(b"player-view\n") {
        Ok((ExecutionPath::PlayerView, source))
    } else {
        Err(ComplianceError::invalid(
            "missing or unknown paired boundary selector",
        ))
    }
}

fn serve_batch_execution<R: BufRead, W: Write, const ENVELOPE_BYTES: usize>(
    reader: &mut R,
    writer: &mut W,
    select: impl Fn(&[u8]) -> Result<(ExecutionPath, &[u8]), ComplianceError>,
    mut execute: impl FnMut(&[u8], ExecutionPath) -> Result<AdapterResult, ComplianceError>,
) -> Result<(), ComplianceError> {
    let metadata = serde_json::to_vec(&capabilities())
        .map_err(|error| ComplianceError::fault(format!("encode capabilities: {error}")))?;
    vizier_compliance_core::batch::run_batch_with_envelope::<R, W, ENVELOPE_BYTES>(
        reader,
        writer,
        &metadata,
        |payload| adapter_result(select(payload).and_then(|(path, source)| execute(source, path))),
    )
    .map_err(|error| match error {
        vizier_compliance_core::batch::BatchError::Io { operation, source } => {
            ComplianceError::io(operation, source)
        }
        error => ComplianceError::invalid(error.to_string()),
    })
}

const fn error_code(kind: ComplianceErrorKind) -> u8 {
    match kind {
        ComplianceErrorKind::RecipientRejected => 1,
        ComplianceErrorKind::Invalid => 2,
        ComplianceErrorKind::Unsupported => 3,
        ComplianceErrorKind::EngineFault | ComplianceErrorKind::Io => 4,
    }
}

#[cfg(test)]
#[path = "adapter_cast_payment_tests.rs"]
mod cast_payment_tests;

// Titania's Vanguard card has a published ID outside the ordinary playtest pool.
// Ordinary cards can enter that pool as their rules gain engine support.
#[cfg(test)]
const VANGUARD_TITANIA: &str = "024cfe2e-d3c0-4341-bb70-67664ed1595d";

#[cfg(test)]
fn assert_unavailable_oracle_id(source: &str) {
    assert!(crate::is_published_oracle_id(VANGUARD_TITANIA));
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute_source_with_path(source.as_bytes(), "unavailable", path);
        let diagnostic = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, 3, "{diagnostic}");
        assert!(diagnostic.contains(VANGUARD_TITANIA), "{diagnostic}");
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::{ability_list, execute_source, parse_input, run_batch};

    const BOLT: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/01-life/bolt-damages-player.mtg"
    ));

    #[test]
    fn single_and_batch_results_are_identical() {
        crate::corpus_aura_mana_review_tests::counter_mana_and_block_restrictions();
        crate::corpus_modal_packet_review_tests::assert_packet_behavior();
        crate::descend_foundation_tests::descend_generic_proofs_agree_through_recipient_roots();
        crate::resolve_speed_megamorph_packet_tests::run_packet_regressions();
        crate::damage_activation_tests::assert_damage_activation_regressions();
        let single = execute_source(BOLT, "bolt.mtg");
        let mut session = super::fixture_session();
        assert_eq!(session(BOLT, "bolt.mtg"), single);
        assert_eq!(
            session(b"invalid", "bad.mtg"),
            execute_source(b"invalid", "bad.mtg")
        );
        assert_eq!(session(BOLT, "bolt.mtg"), single);
        let mut request = format!("MTCB 2\nCASE 7 {}\n", BOLT.len()).into_bytes();
        request.extend_from_slice(BOLT);
        request.push(b'\n');
        let mut reader = Cursor::new(request);
        let mut output = Vec::new();

        run_batch(&mut reader, &mut output).expect("batch");
        assert_eq!(single.code, 0);
        assert!(output.ends_with(&[single.output, b"\n".to_vec()].concat()));
    }

    #[test]
    fn ability_list_reports_printed_ordinals_after_a_keyword_clause() {
        crate::required_block_foundation_tests::static_exemplars_agree_through_recipients();
        crate::player_hexproof_foundation_tests::teyo_wall_defender_rejects_attack_even_with_haste(
        );
        crate::outlast_foundation_tests::outlast_resolution_and_grant_agree_through_both_recipients(
        );
        crate::reach_activation_packet_tests::canonical_cases_match_on_both_boundaries();
        let output = ability_list("Colossus of Sardia").expect("known card");
        assert_eq!(output, b"printed 2\nprinted 3\n");
    }

    #[test]
    fn cast_action_selects_its_oracle_candidate_for_expansion() {
        crate::required_block_foundation_tests::menace_named_subject_and_costs_agree_through_recipients();
        crate::player_hexproof_foundation_tests::leyline_opening_permission_can_be_declined();
        crate::outlast_enlist_packet_review_tests::counter_grants_require_the_matching_counter_on_each_creature();
        crate::outlast_foundation_tests::outlast_timing_and_cost_refusals_agree_through_both_recipients();
        crate::descend_foundation_tests::descend_exemplars_agree_through_recipient_roots();
        let source = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/sets/EMN/contingency-plan.mtg"
        ));
        let source_text = std::str::from_utf8(source).expect("case text");
        assert!(
            super::candidate_names(&parse_input(source_text, "candidates").unwrap())
                .contains(&"Contingency Plan".to_owned())
        );
        let expanded = super::expand_source(source, "contingency-plan.mtg")
            .expect("cast candidate expands through the typed adapter");
        assert!(!expanded.is_empty());
        let quoted = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/sets/PTK/kongming-sleeping-dragon.mtg"
        ));
        let quoted_input = parse_input(quoted, "quoted card name").unwrap();
        assert!(
            super::candidate_names(&quoted_input)
                .contains(&"Kongming, \"Sleeping Dragon\"".to_owned())
        );
        super::expand_source(quoted.as_bytes(), "quoted-oracle-name.mtg")
            .expect("quoted candidate expands through typed tokens");
    }
    #[test]
    fn targeted_learn_reconstructs_choices_without_repeating_primary_effects() {
        crate::player_view_council_dilemma_tests::completed_ballot_payoffs_agree_through_both_adapters();
        crate::outlast_foundation_tests::outlast_grant_scope_refusals_agree_through_both_recipients(
        );
        macro_rules! fixture {
            ($path:literal) => {
                (
                    $path,
                    include_bytes!(concat!("../../../compliance/cases/", $path, ".mtg")).as_slice(),
                    include_str!(concat!("../../../compliance/cases/", $path, ".check")),
                )
            };
        }
        let cases = [
            fixture!("foundation/learn/targeted-composition"),
            fixture!("foundation/learn/targeted-composition-illegal"),
            fixture!("sets/STX/guiding-voice"),
            fixture!("sets/STX/enthusiastic-study"),
            fixture!("sets/STX/arcane-subtraction"),
            fixture!("sets/STX/igneous-inspiration"),
            fixture!("sets/STX/study-break"),
        ];
        let sources = cases
            .iter()
            .map(|(_, source, _)| *source)
            .collect::<Vec<_>>();
        let mut run = super::fixture_session_for_sources(&sources).expect("Learn fixtures");
        for (name, source, expected) in cases {
            let native = run(source, name, crate::ExecutionPath::Native);
            let recipient = run(source, name, crate::ExecutionPath::PlayerView);
            let code = u8::from(expected.starts_with("illegal;"));
            assert_eq!(
                native.code,
                code,
                "native {name}: {}",
                String::from_utf8_lossy(&native.output)
            );
            assert_eq!(
                recipient.code,
                code,
                "recipient {name}: {}",
                String::from_utf8_lossy(&recipient.output)
            );
            if code == 0 {
                assert_eq!(native.output, recipient.output, "reconstructed {name}");
                let observation = String::from_utf8(native.output).expect("observation");
                for fact in expected
                    .lines()
                    .filter(|line| !line.is_empty() && *line != "legal;")
                {
                    assert!(
                        observation.lines().any(|line| line == fact),
                        "{name}: missing {fact} in {observation}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "adapter_paired_tests.rs"]
mod paired_tests;

#[cfg(test)]
mod oracle_id_contract_tests {
    use super::*;
    const CASE: &str =
        include_str!("../../../compliance/cases/foundation/01-life/bolt-damages-player.mtg");
    const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

    fn source(reference: &str) -> String {
        assert!(CASE.contains(BOLT));
        CASE.replace(BOLT, reference)
    }

    fn named_cast() -> String {
        CASE.replace(
            &format!("cast oracle \"{BOLT}\""),
            "cast \"Lightning Bolt\"",
        )
    }

    #[test]
    fn oracle_id_direct_cast_and_parity() {
        let legacy = named_cast().replace("compliance = 5;", "compliance = 3;");
        let reference = execute_source(legacy.as_bytes(), "legacy");
        assert_eq!(reference.code, 0);
        let id_source = source(BOLT);
        let native = execute_source(id_source.as_bytes(), "id");
        assert_eq!(
            native.code,
            0,
            "{}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(native.output, reference.output);
        let recipient =
            execute_source_with_path(id_source.as_bytes(), "id", ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "{}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output);
    }

    #[test]
    fn oracle_id_rejects_malformed_and_legacy_and_refuses_unavailable() {
        assert_eq!(execute_source(source("bad").as_bytes(), "bad").code, 2);
        let legacy = source(BOLT).replace("compliance = 5;", "compliance = 3;");
        assert_eq!(execute_source(legacy.as_bytes(), "legacy-id").code, 2);
        assert_eq!(
            execute_source(
                source("00000000-0000-4000-8000-000000000000").as_bytes(),
                "unknown"
            )
            .code,
            2
        );
        assert_unavailable_oracle_id(&source(VANGUARD_TITANIA));
        let wrong_release = source(BOLT).replace("oracle-2026-08-22", "oracle-2000-01-01");
        assert_eq!(execute_source(wrong_release.as_bytes(), "release").code, 2);
        let legacy_release = named_cast()
            .replace("compliance = 5;", "compliance = 3;")
            .replace("oracle-2026-08-22", "oracle-2000-01-01");
        assert_eq!(
            execute_source(legacy_release.as_bytes(), "legacy-release").code,
            3
        );
    }

    #[test]
    fn version_five_rejects_local_definitions() {
        let legacy = include_str!("../../../compliance/spec/vectors/valid/local-choice.mtg");
        assert!(parse_input(legacy, "legacy-local").is_ok());
        let new_version = legacy.replace("compliance = 3;", "compliance = 5;");
        assert!(parse_input(&new_version, "v5-local").is_err());
        assert!(parse_input(&named_cast(), "v5-name-cast").is_err());
        let named_state = source(BOLT).replace("player A { life = 20; }", "player A { life = 20; }\n  card \"Lightning Bolt\" as $extra { owner = A; zone = hand; }");
        assert!(parse_input(&named_state, "v5-name-state").is_err());
        assert!(crate::is_published_oracle_id(BOLT));
        assert!(
            parse_input(
                &source("d4e0749a-e179-4c19-8536-bf8f1a198549"),
                "v5-supplemental-id",
            )
            .is_ok()
        );
        assert!(!crate::is_published_oracle_id(
            "00000000-0000-4000-8000-000000000000"
        ));
    }

    #[test]
    fn oracle_id_state_card_cast_by_alias() {
        let text = source(BOLT)
            .replace("player A { life = 20; }", &format!("player A {{ life = 20; }}\n  card oracle \"{BOLT}\" as $extra {{ owner = B; zone = hand; }}"))
            .replace(&format!("cast oracle \"{BOLT}\" as $bolt"), "cast $extra");
        let native = execute_source(text.as_bytes(), "state-cast");
        assert_eq!(
            native.code,
            0,
            "{}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient =
            execute_source_with_path(text.as_bytes(), "state-cast", ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "{}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output);
    }

    #[test]
    fn oracle_id_state_card_is_resolved() {
        let text = source(BOLT).replace("player A { life = 20; }", &format!("player A {{ life = 20; }}\n  card oracle \"{BOLT}\" as $extra {{ owner = A; zone = hand; }}"));
        let result = execute_source(text.as_bytes(), "state-id");
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[cfg(test)]
mod oracle_companion_contract_tests {
    use super::*;
    const JEGANTHA: &str = "f0587c55-06c1-4930-a62e-668f37464ce9";
    const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
    const COURSER: &str = "e876d1fc-3acd-41a3-a34b-2bfa83204393";
    const CASE: &str =
        include_str!("../../../compliance/cases/foundation/companion/condition-2.mtg");
    const UNCHOSEN: &str =
        include_str!("../../../compliance/cases/foundation/companion/not-declared.mtg");

    fn ids(source: &str) -> String {
        source
            .replace("compliance = 3;", "compliance = 5;")
            .replace("card \"Forest\"", &format!("card oracle \"{FOREST}\""))
            .replace(
                "card \"Nessian Courser\"",
                &format!("card oracle \"{COURSER}\""),
            )
            .replace(
                "outside_game = [\"Jegantha, the Wellspring\"]",
                &format!("outside_game = [oracle \"{JEGANTHA}\"]"),
            )
            .replace(
                "companion = \"Jegantha, the Wellspring\"",
                &format!("companion = oracle \"{JEGANTHA}\""),
            )
    }

    #[test]
    fn typed_companion_matches_legacy_and_recipient_boundary() {
        let legacy = CASE.replace(
            "outside_game = [\"Jegantha, the Wellspring\"]",
            "outside_game = [\"Forest\", \"Jegantha, the Wellspring\"]",
        );
        let v5 = ids(&legacy).replace(
            "outside_game = [\"Forest\", \"Jegantha, the Wellspring\"]",
            &format!("outside_game = [oracle \"{FOREST}\", oracle \"{JEGANTHA}\"]"),
        );
        let reference = execute_source(legacy.as_bytes(), "legacy");
        let native = execute_source(v5.as_bytes(), "typed");
        assert_eq!(
            reference.code,
            0,
            "{}",
            String::from_utf8_lossy(&reference.output)
        );
        assert_eq!(
            native.code,
            0,
            "{}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(native.output, reference.output);
        let recipient = execute_source_with_path(v5.as_bytes(), "typed", ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "{}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output);
    }

    #[test]
    fn outside_only_ids_are_collected_and_unchosen_remains_illegal() {
        let v5 = ids(UNCHOSEN);
        assert!(
            candidate_names(&parse_input(&v5, "unchosen candidate").unwrap())
                .contains(&format!("oracle:{JEGANTHA}"))
        );
        assert_eq!(execute_source(v5.as_bytes(), "unchosen").code, 1);
        assert_eq!(
            execute_source_with_path(v5.as_bytes(), "unchosen", ExecutionPath::PlayerView).code,
            1
        );
    }

    #[test]
    fn malformed_unknown_missing_and_unselected_are_distinct() {
        let v5 = ids(CASE);
        let invalid = v5.replace(JEGANTHA, "bad");
        assert_eq!(execute_source(invalid.as_bytes(), "malformed").code, 2);
        let unknown = v5.replace(JEGANTHA, "00000000-0000-4000-8000-000000000000");
        assert_eq!(execute_source(unknown.as_bytes(), "unknown").code, 2);
        assert_unavailable_oracle_id(&v5.replace(JEGANTHA, VANGUARD_TITANIA));
        let not_in_pool = v5.replace(
            &format!("companion = oracle \"{JEGANTHA}\""),
            &format!("companion = oracle \"{FOREST}\""),
        );
        assert_eq!(
            execute_source(not_in_pool.as_bytes(), "not-in-pool").code,
            2
        );
        let legacy_spelling = v5.replace(
            &format!("companion = oracle \"{JEGANTHA}\""),
            "companion = \"Jegantha, the Wellspring\"",
        );
        assert_eq!(
            execute_source(legacy_spelling.as_bytes(), "v5-name").code,
            2
        );
        let wrong_version = v5.replace("compliance = 5;", "compliance = 3;");
        assert_eq!(execute_source(wrong_version.as_bytes(), "v3-id").code, 2);
    }
}
