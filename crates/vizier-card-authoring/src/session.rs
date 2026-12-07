//! Bounded command buffers shared by the native probe and the WASM bridge.
use crate::{AuthoringError, MAX_LOCAL_SOURCE_BYTES, MAX_SOURCE_BYTES, PreparedMtgCompiler};
use serde_json::{Value, json};

pub const MAX_INPUT_BYTES: usize = MAX_SOURCE_BYTES * 2;
pub const MAX_OUTPUT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default)]
pub struct AuthoringSession {
    pub(crate) input: Vec<u8>,
    pub(crate) output: Vec<u8>,
    pub(crate) artifact: Vec<u8>,
    compiler: Option<PreparedMtgCompiler>,
}

impl AuthoringSession {
    pub fn input_mut(&mut self) -> &mut [u8] {
        &mut self.input
    }
    #[must_use]
    pub fn output(&self) -> &[u8] {
        &self.output
    }
    #[must_use]
    pub fn artifact(&self) -> &[u8] {
        &self.artifact
    }

    /// Allocates a host-writable input buffer. Old result buffers are invalidated.
    #[must_use]
    pub fn allocate(&mut self, length: usize) -> bool {
        self.output.clear();
        self.artifact.clear();
        self.input.clear();
        if length > MAX_INPUT_BYTES {
            return false;
        }
        self.input.resize(length, 0);
        true
    }

    /// Replaces the compiler with the exact base described by the input buffer.
    /// Input is the artifact followed by its exact pinned JSONL source bytes.
    pub fn prepare(&mut self, artifact_length: usize) -> bool {
        self.compiler = None;
        self.output.clear();
        self.artifact.clear();
        let result = self.prepare_inner(artifact_length);
        self.input.clear();
        match result {
            Ok(compiler) => {
                let capabilities = [
                    "oracle-source-v1",
                    "guided-vocabulary-v1",
                    "mana-cost-v1",
                    "local-catalog-v1",
                    "append-catalog-v1",
                    "oracle-grammar-v1",
                ];
                self.output = json!({"ok":true,"base_hash":hex(compiler.base_hash().0),
                    "capabilities":capabilities,"vocabulary":compiler.vocabulary()})
                .to_string()
                .into_bytes();
                if self.output.len() > MAX_OUTPUT_BYTES {
                    return self.fail(&AuthoringError::Limit);
                }
                self.compiler = Some(compiler);
                true
            }
            Err(error) => self.fail(&error),
        }
    }

    fn prepare_inner(&self, artifact_length: usize) -> Result<PreparedMtgCompiler, AuthoringError> {
        if artifact_length > MAX_SOURCE_BYTES || artifact_length > self.input.len() {
            return Err(AuthoringError::Limit);
        }
        let (base, sources) = self.input.split_at(artifact_length);
        if sources.len() > MAX_SOURCE_BYTES {
            return Err(AuthoringError::Limit);
        }
        PreparedMtgCompiler::prepare_published(base.to_vec(), sources)
    }

    /// Compiles the input JSON array of local revisions without changing any match.
    pub fn compile(&mut self) -> bool {
        self.compile_input(false)
    }

    /// Compiles local Oracle drafts, deriving metadata through the source adapter.
    pub fn compile_oracle(&mut self) -> bool {
        self.compile_input(true)
    }

    /// Input: exact parent artifact followed by local Oracle source JSON.
    pub fn extend_oracle(&mut self, parent_length: usize) -> bool {
        self.output.clear();
        self.artifact.clear();
        let result = (|| {
            if parent_length == 0 || parent_length >= self.input.len() {
                return Err(AuthoringError::Limit);
            }
            let compiler = self.compiler.as_ref().ok_or(AuthoringError::BaseMismatch)?;
            let (parent, source) = self.input.split_at(parent_length);
            let sources = serde_json::from_slice(source).map_err(AuthoringError::Source)?;
            compiler.extend_oracle(parent, sources)
        })();
        self.input.clear();
        self.store_compilation(result)
    }

    fn compile_input(&mut self, oracle_only: bool) -> bool {
        self.output.clear();
        self.artifact.clear();
        let result = self.compile_inner(oracle_only);
        self.input.clear();
        self.store_compilation(result)
    }

    fn store_compilation(&mut self, result: Result<crate::AuthoredPack, AuthoringError>) -> bool {
        match result {
            Ok(pack) => {
                let metadata = json!({"ok":true,"base_hash":hex(pack.base_hash.0),
                    "catalog_hash":hex(pack.catalog_hash.0),"pack_hash":hex(pack.pack_hash.0),"definitions":pack.definitions,"references":pack.references});
                let output = metadata.to_string().into_bytes();
                if output.len() > MAX_OUTPUT_BYTES || pack.bytes.len() > MAX_OUTPUT_BYTES {
                    return self.fail(&AuthoringError::Limit);
                }
                self.output = output;
                self.artifact = pack.bytes;
                true
            }
            Err(error) => self.fail(&error),
        }
    }

    fn compile_inner(&self, oracle_only: bool) -> Result<crate::AuthoredPack, AuthoringError> {
        if self.input.len() > MAX_LOCAL_SOURCE_BYTES {
            return Err(AuthoringError::Limit);
        }
        let compiler = self.compiler.as_ref().ok_or(AuthoringError::BaseMismatch)?;
        let sources = serde_json::from_slice(&self.input).map_err(AuthoringError::Source)?;
        if oracle_only {
            compiler.compile_oracle(sources)
        } else {
            compiler.compile(sources)
        }
    }

    /// Checks one JSON string/null cost field without needing a prepared base.
    /// Like other commands, this invalidates previous result/artifact buffers.
    pub fn parse_cost(&mut self) -> bool {
        self.output.clear();
        self.artifact.clear();
        if self.input.len() > vizier_content_magic_compiler::MAX_AUTHORING_COST_BYTES * 6 + 2 {
            self.input.clear();
            return self.fail(&AuthoringError::Limit);
        }
        let value: Result<Option<String>, _> = serde_json::from_slice(&self.input);
        self.input.clear();
        let value = match value {
            Ok(value) => value,
            Err(error) => return self.fail(&AuthoringError::Source(error)),
        };
        let (ok, output) =
            match vizier_content_magic_compiler::parse_authoring_mana_cost(value.as_deref()) {
                Ok(cost) => (true, json!({"ok":true,"cost":cost})),
                Err(error) => (
                    false,
                    json!({"ok":false,"kind":"mana_cost","diagnostics":[error]}),
                ),
            };
        self.output = output.to_string().into_bytes();
        ok
    }

    fn fail(&mut self, error: &AuthoringError) -> bool {
        let diagnostics = match error {
            AuthoringError::Compilation(vizier_content_magic_compiler::CatalogCompilationError::Compilation(coverage)) =>
                coverage.diagnostics.iter().map(|diagnostic| json!({
                    "reason":diagnostic.reason.code(),"face":diagnostic.face,"ability":diagnostic.ability,
                    "source_start":diagnostic.source_start,"source_end":diagnostic.source_end,"detail":diagnostic.detail
                })).collect::<Vec<Value>>(),
            _ => Vec::new(),
        };
        let kind = match error {
            AuthoringError::Limit => "limit",
            AuthoringError::BaseMismatch => "base_mismatch",
            AuthoringError::ExpectedLocalIdentity => "identity",
            AuthoringError::Source(_) | AuthoringError::UnexpectedKeywordMetadata => "source",
            AuthoringError::OracleGrammar(_) => "oracle_grammar",
            AuthoringError::Artifact(_) => "artifact",
            AuthoringError::Compilation(_) => "compilation",
            AuthoringError::Admission(_) => "admission",
            AuthoringError::Rendering(_) | AuthoringError::PresentationReference => "rendering",
        };
        self.output =
            json!({"ok":false,"kind":kind,"detail":error.to_string(),"diagnostics":diagnostics})
                .to_string()
                .into_bytes();
        if self.output.len() > MAX_OUTPUT_BYTES {
            self.output = br#"{"ok":false,"kind":"limit","diagnostics":[]}"#.to_vec();
        }
        false
    }
}

fn hex(bytes: [u8; 32]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(64);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("writing to String");
    }
    text
}
