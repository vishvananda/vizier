//! Magic Oracle probes through the public card compiler and catalog renderer.
use crate::ExportError;
use crate::document::{Context, Shape};
use crate::measure::{Compiler, Outcome};
use std::collections::BTreeMap;
use vizier_content_magic::{ReminderPolicy, RulesTextRenderer};
use vizier_content_magic_compiler::{
    CardSource, CatalogRulesTextPolicy, OracleGrammarCompiler, compile_catalog, default_ruleset,
};
use vizier_content_text::evidence::format_hash;
use vizier_rules::Ruleset;

pub struct MtgCompiler {
    rules: Ruleset,
    grammar: &'static OracleGrammarCompiler,
}
impl MtgCompiler {
    /// # Errors
    /// Returns a grammar initialization or ruleset construction failure.
    pub fn new() -> Result<Self, ExportError> {
        Ok(Self {
            rules: default_ruleset()
                .map_err(|error| ExportError::Compiler(format!("{error:?}")))?,
            grammar: OracleGrammarCompiler::shared()
                .map_err(|error| ExportError::Compiler(error.to_string()))?,
        })
    }
    fn outcome(&self, source: &CardSource) -> Result<Outcome, String> {
        let card = self
            .grammar
            .compile(source, &self.rules)
            .map_err(|coverage| {
                format!(
                    "card {} did not compile: {:?}",
                    coverage.oracle_id, coverage.diagnostics
                )
            })?;
        let syntax = card
            .abilities
            .iter()
            .find(|ability| ability.intrinsic)
            .map(|ability| ability.syntax_form.clone())
            .or_else(|| card.coverage.syntax_forms.first().cloned());
        let compiled = compile_catalog(
            &self.rules,
            vec![card],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .map_err(|error| format!("{error}"))?;
        let catalog = &compiled.catalog;
        let card = catalog.cards.first().ok_or("empty catalog")?;
        let canonical = RulesTextRenderer::new(catalog, ReminderPolicy::None)
            .render_face(card.id, card.default_face)
            .plain_text(catalog)
            .ok();
        Ok(Outcome {
            accepted: true,
            syntax,
            canonical,
            refusal: None,
        })
    }
}
impl Compiler for MtgCompiler {
    fn identity(&self) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("game".into(), "mtg".into()),
            (
                "compiler_hash".into(),
                format_hash(OracleGrammarCompiler::compiler_hash()),
            ),
            (
                "ruleset_hash".into(),
                format_hash(vizier_core::Hash256(self.rules.hash().0)),
            ),
        ])
    }
    fn compile(&mut self, context: &Context, _shape: Shape, text: &str) -> Outcome {
        let mut card = context.card.clone();
        card["oracle_text"] = serde_json::Value::String(text.to_owned());
        let source = match serde_json::from_value::<CardSource>(card) {
            Ok(mut source) => {
                source.keywords.clear();
                source
            }
            Err(error) => return refused(format!("probe card: {error}")),
        };
        self.outcome(&source).unwrap_or_else(refused)
    }
}
fn refused(reason: String) -> Outcome {
    Outcome {
        refusal: Some(reason),
        ..Outcome::default()
    }
}
