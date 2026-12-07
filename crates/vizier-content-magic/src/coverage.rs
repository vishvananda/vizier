use std::collections::{BTreeMap, BTreeSet};

use vizier_rules::Capability;

use crate::Layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoverageStatus {
    DataOnly,
    Parsed,
    Native,
    Unsupported,
    Verified,
    /// Authoring-only native admission; not official promotion evidence.
    LocalValidated,
}

impl CoverageStatus {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::DataOnly => "data_only",
            Self::Parsed => "parsed",
            Self::Native => "native",
            Self::Unsupported => "unsupported",
            Self::Verified => "verified",
            Self::LocalValidated => "local_validated",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnsupportedReason {
    InvalidSource,
    UnsupportedLayout,
    UnsupportedKeyword,
    UnsupportedSyntax,
    InvalidIr,
    MissingFixture,
    /// Compiled, but its public rules text has no canonical rendering.
    UnrenderableRulesText,
    /// A mana cost holds a symbol that no match payment path accepts.
    UnpayableCost,
}

impl UnsupportedReason {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidSource => "invalid_source",
            Self::UnsupportedLayout => "unsupported_layout",
            Self::UnsupportedKeyword => "unsupported_keyword",
            Self::UnsupportedSyntax => "unsupported_syntax",
            Self::InvalidIr => "invalid_ir",
            Self::MissingFixture => "missing_fixture",
            Self::UnrenderableRulesText => "unrenderable_rules_text",
            Self::UnpayableCost => "unpayable_cost",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub reason: UnsupportedReason,
    pub face: Option<usize>,
    pub ability: Option<usize>,
    pub source_start: usize,
    pub source_end: usize,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardCoverage {
    pub oracle_id: String,
    pub local_id: Option<crate::LocalCardId>,
    pub layout: Layout,
    pub status: CoverageStatus,
    pub syntax_forms: BTreeSet<String>,
    pub mechanic_ids: BTreeSet<String>,
    pub required_capabilities: BTreeSet<Capability>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoverageReport {
    pub cards: Vec<CardCoverage>,
    pub by_status: BTreeMap<CoverageStatus, usize>,
    pub by_reason: BTreeMap<UnsupportedReason, usize>,
    pub by_layout: BTreeMap<Layout, usize>,
    pub by_mechanic: BTreeMap<String, usize>,
}

impl CoverageReport {
    #[must_use]
    pub fn from_cards(cards: impl IntoIterator<Item = CardCoverage>) -> Self {
        let mut report = Self::default();
        for card in cards {
            *report.by_status.entry(card.status).or_default() += 1;
            *report.by_layout.entry(card.layout).or_default() += 1;
            for reason in card.diagnostics.iter().map(|diagnostic| diagnostic.reason) {
                *report.by_reason.entry(reason).or_default() += 1;
            }
            for mechanic in &card.mechanic_ids {
                *report.by_mechanic.entry(mechanic.clone()).or_default() += 1;
            }
            report.cards.push(card);
        }
        report
    }
}
