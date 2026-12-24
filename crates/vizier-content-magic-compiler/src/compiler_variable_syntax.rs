//! Bind printed X clauses to their verified spell carriers.
#[cfg(feature = "oracle-grammar")]
use super::VariableConstraints;
use crate::{AbilityContextSource, AbilityContextSubject, AbilityContextSyntax, CompiledAbility};
use vizier_content_text::syntax::{Recognized, Registered, SyntaxForm, SyntaxFormRegistry};

#[derive(Clone)]
pub(crate) struct FaceConstraints {
    origins: Vec<AbilityContextSyntax>,
}
impl FaceConstraints {
    #[cfg(feature = "oracle-grammar")]
    pub(crate) fn from_oracle(
        constraint: VariableConstraints,
        (start, clause): (usize, &str),
        face: usize,
        clause_index: usize,
    ) -> Option<Self> {
        let [limit, definition] = recognize_registry().forms() else {
            return None;
        };
        let (form, value, expected) = match (constraint.maximum, constraint.definition) {
            (Some(maximum), None) => (
                limit,
                AbilityContextSubject::VariableMaximum(maximum),
                crate::variable_maximum_text(maximum),
            ),
            (
                None,
                Some(value @ crate::VariableDefinition::OpponentGraveyardArtifactOrCreatureCards),
            ) => (
                definition,
                AbilityContextSubject::VariableDefinition(value),
                crate::OPPONENT_GRAVEYARD_X_DEFINITION,
            ),
            _ => return None,
        };
        // The limit can follow the cost that announces X on one line.
        let before = clause.strip_suffix(expected)?;
        if !before.is_empty() && !before.ends_with(". ") {
            return None;
        }
        let (start, clause) = (start + before.len(), &clause[before.len()..]);
        let origin = locate(
            Recognized { form, value }.into_registered(),
            start,
            clause,
            face,
            clause_index,
        );
        Some(Self {
            origins: vec![origin],
        })
    }
    pub(crate) fn record(&self, abilities: &mut [CompiledAbility]) {
        if self.origins.is_empty() {
            return;
        }
        for ability in abilities {
            if !ability.intrinsic {
                continue;
            }
            ability.context_syntax.extend(
                self.origins
                    .iter()
                    .filter(|origin| {
                        let source = origin.value();
                        source.face_index == ability.face_index
                            && source.subject.matches_spec(&ability.spec)
                    })
                    .cloned(),
            );
        }
    }
}
fn locate(
    parsed: Registered<AbilityContextSubject>,
    start: usize,
    clause: &str,
    face: usize,
    clause_index: usize,
) -> AbilityContextSyntax {
    parsed.map(|subject| AbilityContextSource {
        face_index: u32::try_from(face).expect("source face fits u32"),
        clause_index,
        source_start: start,
        clause: clause.to_owned(),
        subject,
    })
}

fn recognize_registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::new(vec![
            SyntaxForm {
                id: "mtg.context.variable.maximum",
                mechanic: "casting.variable-maximum",
                recognizer: (),
                fixtures: &["fixtures/cards/registered-variable-constraints.jsonl"],
            },
            SyntaxForm {
                id: "mtg.context.variable.definition",
                mechanic: "casting.variable-definition",
                recognizer: (),
                fixtures: &["fixtures/cards/registered-variable-constraints.jsonl"],
            },
        ])
        .expect("variable clause registrations have fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(recognize_registry())
}
