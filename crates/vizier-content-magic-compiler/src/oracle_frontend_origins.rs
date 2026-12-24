//! Bind the parsed Oracle face and its emitted definitions before catalog admission.

use std::{ops::Range, sync::Arc};

use oracle_ir_grammar::model::ir;
use sha2::{Digest, Sha256};

use crate::{CompiledCard, Diagnostic, NormalizedCard, UnsupportedReason};

/// An ordered binding for one top-level node of the parsed face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::compiler) struct AstNode {
    pub programs: Range<usize>,
    pub frames: Range<usize>,
    pub companion_of: Option<usize>,
    pub prototype_inset: bool,
    /// A keyword the node declares. The face's keyword list holds it, and
    /// the node has no definition.
    pub keyword: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::compiler) struct AstFace {
    digest: vizier_core::Hash256,
    nodes: Vec<AstNode>,
    keyword_positions: Vec<(String, u32)>,
}

impl AstFace {
    pub(in crate::compiler) fn has_keyword_at(&self, keyword: &str, ordinal: u32) -> bool {
        self.keyword_positions
            .iter()
            .any(|(name, position)| *position == ordinal && name.eq_ignore_ascii_case(keyword))
    }

    /// The face declares the keyword through a node.
    pub(in crate::compiler) fn declares(&self, keyword: &str) -> bool {
        self.nodes.iter().any(|node| {
            node.keyword
                .is_some_and(|declared| declared.eq_ignore_ascii_case(keyword))
        })
    }

    /// The keywords the face declares through its nodes.
    pub(in crate::compiler) fn declared_keywords(&self) -> impl Iterator<Item = &'static str> {
        self.nodes.iter().filter_map(|node| node.keyword)
    }

    pub(in crate::compiler) fn new(
        card: &impl serde::Serialize,
        nodes: Vec<AstNode>,
        keyword_positions: Vec<(String, u32)>,
    ) -> Result<Self, serde_json::Error> {
        let mut digest = Sha256::new();
        digest.update(ir::SCHEMA_VERSION.to_le_bytes());
        digest.update(serde_json::to_vec(card)?);
        let digest = vizier_core::Hash256(digest.finalize().into());
        Ok(Self {
            digest,
            nodes,
            keyword_positions,
        })
    }
}

/// Only the grammar frontend can attach AST bindings. The ordinary ability
/// and frame source snapshots independently seal the emitted values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::compiler) struct OracleGrammarOrigins {
    card: Arc<NormalizedCard>,
    faces: Arc<[AstFace]>,
}

impl OracleGrammarOrigins {
    pub(in crate::compiler) fn capture(card: &NormalizedCard, faces: Vec<AstFace>) -> Self {
        Self {
            card: Arc::new(card.clone()),
            faces: faces.into(),
        }
    }

    pub(in crate::compiler) fn capture_final_frame(&mut self, card: &NormalizedCard) {
        if self.card.as_ref() != card {
            self.card = Arc::new(card.clone());
        }
    }

    pub(super) fn declares(&self, face: usize, keyword: &str) -> bool {
        self.faces
            .get(face)
            .is_some_and(|binding| binding.declares(keyword))
    }

    /// The keywords that node-lowered AST nodes declare, by face.
    #[cfg(test)]
    pub(in crate::compiler) fn declared_keywords(
        &self,
    ) -> impl Iterator<Item = (usize, &'static str)> + '_ {
        self.faces
            .iter()
            .enumerate()
            .flat_map(|(index, face)| face.declared_keywords().map(move |name| (index, name)))
    }

    /// A grouped keyword line declares its fragments in AST order.
    pub(super) fn node_keyword_position(
        &self,
        face: usize,
        keyword: &str,
        programs: &[crate::CompiledAbility],
    ) -> Option<(usize, usize)> {
        let binding = self.faces.get(face)?;
        // A bare keyword can be a flag or a program. A parameterized
        // program (e.g. Ward {2}) supplies its own text and operands.
        if !binding.nodes.iter().any(|node| {
            node.keyword
                .is_some_and(|name| name.eq_ignore_ascii_case(keyword))
                && (node.programs.is_empty()
                    || programs
                        .get(node.programs.start)
                        .is_some_and(|ability| ability.source.eq_ignore_ascii_case(keyword)))
        }) {
            return None;
        }
        let (index, (_, ordinal)) = binding
            .keyword_positions
            .iter()
            .enumerate()
            .find(|(_, (name, _))| name.eq_ignore_ascii_case(keyword))?;
        Some((usize::try_from(*ordinal).ok()?, index))
    }

    pub(super) fn keyword_ordinal(&self, face: usize, keyword: &str) -> Option<u32> {
        self.faces
            .get(face)?
            .keyword_positions
            .iter()
            .find_map(|(label, ordinal)| label.eq_ignore_ascii_case(keyword).then_some(*ordinal))
    }

    pub(super) fn validate(&self, compiled: &CompiledCard) -> Result<(), Diagnostic> {
        if self.card.as_ref() != &compiled.card {
            return Err(diagnostic(
                None,
                None,
                0,
                "Oracle AST source frame was edited".into(),
            ));
        }
        let mut previous_program_end = 0;
        let mut previous_frame_end = 0;
        for (face_index, face) in self.faces.iter().enumerate() {
            for (index, node) in face.nodes.iter().enumerate() {
                let programs_match = node.programs.start >= previous_program_end
                    && compiled
                        .abilities
                        .get(node.programs.clone())
                        .is_some_and(|programs| {
                            programs.iter().all(|ability| {
                                usize::try_from(ability.face_index) == Ok(face_index)
                            })
                        });
                let frames_match = node.frames.start == previous_frame_end
                    && compiled
                        .frame_syntax
                        .get(node.frames.clone())
                        .is_some_and(|frames| {
                            frames
                                .iter()
                                .all(|frame| frame.value().face_index == face_index)
                        });
                let has_program_or_frame = !node.programs.is_empty() || !node.frames.is_empty();
                // A node that declares a keyword defines it only while the
                // face lists it, with or without a program.
                let listed = node.keyword.is_none_or(|keyword| {
                    compiled
                        .card
                        .keywords
                        .iter()
                        .any(|listed| listed.eq_ignore_ascii_case(keyword))
                });
                let has_definition = listed
                    && (has_program_or_frame || node.prototype_inset || node.keyword.is_some());
                let prototype_matches = !node.prototype_inset
                    || (compiled.card.layout == crate::Layout::Prototype
                        && self.faces.len() == 2
                        && compiled.card.faces.len() == 2
                        && !has_program_or_frame);
                let binding_matches = match node.companion_of {
                    None => has_definition,
                    Some(owner) => {
                        !has_definition
                            && index != owner
                            && face.nodes.get(owner).is_some_and(|node| {
                                !node.programs.is_empty() && node.companion_of.is_none()
                            })
                    }
                };
                if !programs_match || !frames_match || !binding_matches || !prototype_matches {
                    return Err(diagnostic(
                        Some(face_index),
                        Some(index),
                        compiled.card.faces[face_index].oracle_text.len(),
                        format!(
                            "compiled definition differs from Oracle AST face {:?}",
                            face.digest
                        ),
                    ));
                }
                previous_program_end = node.programs.end;
                previous_frame_end = node.frames.end;
            }
        }
        if previous_frame_end != compiled.frame_syntax.len() {
            return Err(diagnostic(
                None,
                None,
                0,
                "compiled frame receipts have no Oracle AST binding".into(),
            ));
        }
        Ok(())
    }
}

fn diagnostic(
    face: Option<usize>,
    ability: Option<usize>,
    source_end: usize,
    detail: String,
) -> Diagnostic {
    Diagnostic {
        reason: UnsupportedReason::InvalidSource,
        face,
        ability,
        source_start: 0,
        source_end,
        detail,
    }
}

#[cfg(test)]
mod tests {
    use crate::{OracleGrammarCompiler, default_ruleset};

    #[test]
    fn oracle_ast_admission_seals_face_text_and_node_products() {
        let ruleset = default_ruleset().expect("ruleset");
        let compiler = OracleGrammarCompiler::load().expect("pinned grammar");
        let source: crate::CardSource = serde_json::from_str(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000008e01","name":"Generic Oracle Source Witness","layout":"normal","type_line":"Creature","power":"2","toughness":"2","keywords":["Flying"],"oracle_text":"Flying\nWhen this creature enters or dies, create a Food token."}"#,
        )
        .expect("source");
        let card = compiler
            .compile(&source, &ruleset)
            .expect("typed flag and trigger");
        card.validate_sources().expect("original source bindings");

        let mut edited = card.clone();
        edited.card.faces[0].oracle_text =
            "Reach\nWhen this creature enters or dies, create a Food token.".to_owned();
        assert!(edited.validate_sources().is_err());

        let mut missing = card.clone();
        missing.abilities.clear();
        assert!(missing.validate_frame_sources().is_err());
    }
}
