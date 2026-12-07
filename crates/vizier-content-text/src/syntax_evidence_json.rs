//! Strict shared JSON fields; games own subjects and the surrounding versioned envelope.
use crate::{
    evidence::{format_hash, parse_hash},
    syntax_evidence::{Descriptor, Receipt, Span, SyntaxEvidence},
};
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document<K> {
    registrations: Vec<Form>,
    uses: Vec<Use<K>>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Form {
    id: String,
    mechanic: String,
    fixtures: Vec<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Use<K> {
    subject: K,
    syntax: String,
    carrier_hash: String,
    location: String,
    span: Option<Range>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Range {
    start: u32,
    end: u32,
    text: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error<K> {
    InvalidHash,
    Syntax(crate::syntax_evidence::Error<K>),
}
impl<K: Ord + Clone> Document<K> {
    #[must_use]
    pub fn from_evidence(evidence: &SyntaxEvidence<K>) -> Self {
        Self {
            registrations: evidence
                .forms()
                .values()
                .map(|f| Form {
                    id: f.id.clone(),
                    mechanic: f.mechanic.clone(),
                    fixtures: f.fixtures.clone(),
                })
                .collect(),
            uses: evidence
                .uses()
                .iter()
                .map(|(key, value)| Use {
                    subject: key.clone(),
                    syntax: value.syntax.clone(),
                    carrier_hash: format_hash(value.carrier_hash),
                    location: value.location.clone(),
                    span: value.span.as_ref().map(|s| Range {
                        start: s.start,
                        end: s.end,
                        text: s.text.clone(),
                    }),
                })
                .collect(),
        }
    }
    /// Decode checked registration and receipt maps.
    /// # Errors
    /// Refuses malformed hashes, descriptors, uses and duplicate subjects.
    pub fn into_evidence(self) -> Result<SyntaxEvidence<K>, Error<K>> {
        let forms = self.registrations.into_iter().map(|f| Descriptor {
            id: f.id,
            mechanic: f.mechanic,
            fixtures: f.fixtures,
        });
        let uses = self
            .uses
            .into_iter()
            .map(|u| {
                Ok((
                    u.subject,
                    Receipt {
                        syntax: u.syntax,
                        carrier_hash: parse_hash(&u.carrier_hash).ok_or(Error::InvalidHash)?,
                        location: u.location,
                        span: u.span.map(|s| Span {
                            start: s.start,
                            end: s.end,
                            text: s.text,
                        }),
                    },
                ))
            })
            .collect::<Result<Vec<_>, Error<K>>>()?;
        SyntaxEvidence::new(forms, uses).map_err(Error::Syntax)
    }
}
