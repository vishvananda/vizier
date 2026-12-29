//! Read-only cutover input from the pinned Oracle Grammar face release.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use flate2::read::GzDecoder;
use oracle_ir_grammar::{
    export::SourceFace,
    model::{ir, validate},
};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use vizier_rules::Ruleset;

use crate::compiler_fingerprint::{PUBLISHED_ORACLE_FACES_BYTES, PUBLISHED_ORACLE_FACES_SHA256};
use crate::oracle_node::CompilePath;
use crate::{CardCoverage, CardSource, CompiledCard};

use super::{
    FaceReading, OracleGrammarCompiler, OracleGrammarLoadError, Outcome, audit_nodes_with_reading,
    compile_with_reading,
};

/// Published AST readings for a selected set of Oracle identities.
pub struct OracleGrammarSnapshot(BTreeMap<String, BTreeMap<usize, PublishedFace>>);

#[derive(Deserialize)]
struct Header {
    identity: Identity,
    format_version: u32,
}

#[derive(Deserialize)]
struct Identity {
    provider_id: String,
    record_index: usize,
    face_index: usize,
    layout: String,
    record_name: String,
}

#[derive(Deserialize)]
struct PublishedFace {
    identity: Identity,
    name: String,
    source: PrintedSource,
    context: Option<Context>,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Deserialize)]
struct PrintedSource {
    #[serde(default)]
    oracle_text: String,
}

#[derive(Deserialize)]
struct Context {
    characteristics: Value,
    printed_power_toughness: Value,
    station_present: bool,
}

impl OracleGrammarSnapshot {
    /// Verify the pinned compressed asset and retain only the requested cards.
    ///
    /// # Errors
    /// Refuses unexpected bytes, invalid records, or duplicate selected faces.
    pub fn load(path: &Path, requested: &BTreeSet<String>) -> Result<Self, OracleGrammarLoadError> {
        // Decode the same bytes that were verified, even if the path changes.
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| {
                file.take(PUBLISHED_ORACLE_FACES_BYTES + 1)
                    .read_to_end(&mut bytes)
            })
            .map_err(OracleGrammarLoadError::ArchiveIo)?;
        if bytes.len() as u64 != PUBLISHED_ORACLE_FACES_BYTES
            || Sha256::digest(&bytes).as_slice() != PUBLISHED_ORACLE_FACES_SHA256
        {
            return Err(OracleGrammarLoadError::ArchiveDigestMismatch);
        }
        let mut cards = BTreeMap::<String, BTreeMap<usize, PublishedFace>>::new();
        for (index, line) in BufReader::new(GzDecoder::new(bytes.as_slice()))
            .lines()
            .enumerate()
        {
            let line = line.map_err(OracleGrammarLoadError::ArchiveIo)?;
            let header: Header = decode(&line, index)?;
            if !requested.contains(header.identity.provider_id.as_str()) {
                continue;
            }
            if header.format_version != 1 {
                return Err(OracleGrammarLoadError::UnsupportedFaceFormat { line: index + 1 });
            }
            let faces = cards.entry(header.identity.provider_id).or_default();
            if faces
                .values()
                .any(|face| face.identity.record_index != header.identity.record_index)
                || faces.contains_key(&header.identity.face_index)
            {
                return Err(OracleGrammarLoadError::DuplicateFace { line: index + 1 });
            }
            faces.insert(header.identity.face_index, decode(&line, index)?);
        }
        Ok(Self(cards))
    }

    /// Compile a JSONL source record against the loaded published faces.
    ///
    /// # Errors
    /// Returns coverage diagnostics for malformed source or an unsupported face.
    pub fn compile_json_line(
        &self,
        line: &str,
        ruleset: &Ruleset,
    ) -> Result<CompiledCard, Box<CardCoverage>> {
        let source = serde_json::from_str(line)
            .map_err(|error| Box::new(super::super::invalid_json_coverage(&error, line.len())))?;
        self.compile(&source, ruleset)
    }

    /// Bind the entire printing to the selected published readings and lower it.
    ///
    /// # Errors
    /// A missing or different source context, refused reading, or unsupported
    /// lowering returns coverage diagnostics. This entry point has no live parser.
    pub fn compile(
        &self,
        source: &CardSource,
        ruleset: &Ruleset,
    ) -> Result<CompiledCard, Box<CardCoverage>> {
        self.compile_with_path(source, ruleset).1
    }

    /// Compile using the published reading and record the
    /// card-level path, even for a refused card or a zero-program face.
    #[doc(hidden)]
    pub fn compile_with_path(
        &self,
        source: &CardSource,
        ruleset: &Ruleset,
    ) -> (CompilePath, Result<CompiledCard, Box<CardCoverage>>) {
        let mut path = CompilePath::Unselected;
        // Display attribution parses the source of a face that node lowering
        // admits, so it loads the bundled grammar on first use.
        let result = compile_with_reading(
            source,
            ruleset,
            |face| self.read(source, face),
            &|| {
                OracleGrammarCompiler::shared()
                    .map(|compiler| &compiler.0)
                    .map_err(ToString::to_string)
            },
            &mut path,
        );
        (path, result)
    }

    /// Run node lowering over every published face of this printing.
    ///
    /// # Errors
    /// Returns the detail when a face is missing or does not bind.
    pub fn audit_nodes(
        &self,
        source: &CardSource,
    ) -> Result<Vec<crate::oracle_node::AbilityAudit>, crate::oracle_node::NodeAuditError> {
        audit_nodes_with_reading(source, |face| self.read(source, face))
    }

    fn read(&self, source: &CardSource, face: &SourceFace) -> Result<FaceReading, String> {
        let faces = self
            .0
            .get(&source.oracle_id)
            .ok_or("published AST has no printing for this Oracle ID")?;
        if faces.len() != source.card_faces.len().max(1) {
            return Err("published AST face count differs from the source".into());
        }
        let index = face.identity["face_index"]
            .as_u64()
            .and_then(|index| usize::try_from(index).ok())
            .ok_or("invalid source face index")?;
        let reading = faces
            .get(&index)
            .ok_or("published AST is missing a source face")?;
        reading.bind(face).cloned()
    }
}

impl PublishedFace {
    fn bind(&self, face: &SourceFace) -> Result<&FaceReading, String> {
        if face.identity["layout"].as_str() != Some(self.identity.layout.as_str())
            || face.identity["record_name"].as_str() != Some(self.identity.record_name.as_str())
            || self.name != face.name
        {
            return Err("published AST face identity differs from the source".into());
        }
        if self.source.oracle_text != face.text {
            return Err("published AST Oracle text differs from the source".into());
        }
        let reading = self.outcome.unique_reading()?;
        let card = &reading.card;
        let context = self
            .context
            .as_ref()
            .ok_or("published AST has no face context")?;
        let (expected, stats) = face.context.as_ref().map_err(|detail| {
            format!("published AST cannot bind source characteristics: {detail}")
        })?;
        let mut expected = expected.clone();
        if context.station_present {
            // A Station stat box belongs to its conditional animation stage.
            expected.power_toughness = None;
        }
        if context.station_present
            != card
                .abilities
                .iter()
                .any(crate::oracle_node::station::is_declaration)
            || context.printed_power_toughness != json(stats)?
            || context.characteristics != json(&expected)?
            || context.characteristics != json(&card.characteristics)?
        {
            return Err("published AST characteristics differ from the source context".into());
        }
        if card.schema_version != ir::SCHEMA_VERSION || card.name != self.name {
            return Err("published AST reading does not match the face schema or name".into());
        }
        validate::card(card).map_err(|error| format!("invalid published AST reading: {error}"))?;
        Ok(reading)
    }
}

fn decode<'a, T: Deserialize<'a>>(
    line: &'a str,
    index: usize,
) -> Result<T, OracleGrammarLoadError> {
    serde_json::from_str(line).map_err(|source| OracleGrammarLoadError::ArchiveJson {
        line: index + 1,
        source,
    })
}

fn json(value: &impl serde::Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

#[cfg(test)]
mod ordered_tests {
    use super::*;
    use std::num::NonZeroUsize;

    #[test]
    fn public_ordered_methods_preserve_first_error_and_ledger() {
        let snapshot = OracleGrammarSnapshot(BTreeMap::new());
        let ruleset = crate::default_ruleset().unwrap();
        let source = " \n{\n\nnot json\n";
        let expected = snapshot.compile_json_line("{", &ruleset).unwrap_err();
        let fixture = include_str!("../../../fixtures/cards/vertical-slice.jsonl");
        let card =
            crate::compile_oracle_fixture(fixture.lines().next().unwrap(), &ruleset).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        for jobs in [1, 4] {
            let jobs = NonZeroUsize::new(jobs).unwrap();
            let error = snapshot
                .compile_source_ordered(source, &ruleset, jobs)
                .unwrap_err();
            assert!(
                matches!(error, crate::CardPackCompileError::Compilation(ref actual) if **actual == *expected)
            );
            let mut ledger = crate::IdLedger::default();
            let before = ledger.clone();
            let error = snapshot
                .link_ledger_release_ordered(source, &evidence, &mut ledger, jobs)
                .unwrap_err();
            assert!(
                matches!(error, crate::CardPackCompileError::Compilation(ref actual) if **actual == *expected)
            );
            assert_eq!(ledger, before);
        }
    }
}
