//! Shared syntax receipts projected from already admitted Magic source bindings.
//!
//! The carrier is the complete admitted catalog, not a fragment or an overlay
//! identity. Definition spans are local to `AbilitySource.source`; frame/context
//! spans use the reminder-stripped joined clause input retained by those owners.
//! This cold projection does not change the retained v0 promotion format.
use crate::{
    AbilityBindings, AbilityContextSubject, AbilityDefId, CardCastingRestriction,
    CardDeckRestriction, CardDefId, CatalogError, DefinitionCatalog, FaceDefId, FrameBindings,
    FrameSyntaxSubject,
};
use std::collections::BTreeMap;
use vizier_content_text::syntax_evidence::{
    CheckedSyntaxUses, Descriptor, Span, SyntaxEvidence, UnboundReceipt,
};

/// Linked definitions distinguish composite abilities sharing a source ordinal.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum UseKey {
    Ability {
        ability: AbilityDefId,
        face_index: u32,
        ordinal: u32,
        /// Independent context clause; None uses the definition's local source.
        clause_index: Option<u32>,
        syntax_form: String,
        mechanic_id: String,
        occurrence: u32,
    },
    Frame {
        card: CardDefId,
        face: FaceDefId,
        face_index: u32,
        clause_index: u32,
        occurrence: u32,
    },
}

/// Complete current registration inventory, including packages not used by a catalog.
#[must_use]
pub fn inventory() -> Vec<Descriptor> {
    [
        crate::compiler_gift::syntax_inventory(),
        crate::compiler_variable_x::syntax::syntax_inventory(),
        crate::compiler_keywords::syntax_inventory(),
        crate::compiler_ante::syntax_inventory(),
        crate::compiler_casting_timing::syntax_inventory(),
        crate::compiler_commander::syntax_inventory(),
        crate::compiler_partner::syntax_inventory(),
        crate::compiler_commander_rules::syntax_inventory(),
        crate::compiler_deck_copies::syntax_inventory(),
        crate::compiler_bestow::syntax_inventory(),
        crate::compiler_buyback::syntax_inventory(),
        crate::compiler_kicker::syntax_inventory(),
        crate::compiler_flashback::syntax_inventory(),
        crate::compiler_harmonize::syntax_inventory(),
        crate::compiler_freerunning::syntax_inventory(),
        crate::compiler_prowl::syntax_inventory(),
        crate::compiler_spectacle::syntax_inventory(),
        crate::compiler_mayhem::syntax_inventory(),
        crate::compiler_disturb::syntax_inventory(),
        crate::compiler_converted_cast::syntax_inventory(),
        crate::compiler_sneak::syntax_inventory(),
        crate::compiler_splice::syntax_inventory(),
        crate::compiler_escape::syntax_inventory(),
        crate::compiler_mutate::syntax_inventory(),
        crate::compiler_graveyard_discard::syntax_inventory(),
        crate::compiler_evoke::syntax_inventory(),
        crate::compiler_madness::syntax_inventory(),
        crate::compiler_miracle::syntax_inventory(),
        crate::compiler_suspend::syntax_inventory(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn span(start: usize, text: &str) -> Result<Option<Span>, CatalogError> {
    let end = start
        .checked_add(text.len())
        .ok_or(CatalogError::Capacity)?;
    Ok(Some(Span {
        start: u32::try_from(start).map_err(|_| CatalogError::Capacity)?,
        end: u32::try_from(end).map_err(|_| CatalogError::Capacity)?,
        text: text.into(),
    }))
}
fn next<K: Ord>(counts: &mut BTreeMap<K, u32>, key: K) -> Result<u32, CatalogError> {
    let count = counts.entry(key).or_default();
    let current = *count;
    *count = count.checked_add(1).ok_or(CatalogError::Capacity)?;
    Ok(current)
}
fn checked_inventory() -> Result<&'static SyntaxEvidence<UseKey>, CatalogError> {
    type Inventory =
        Result<SyntaxEvidence<UseKey>, vizier_content_text::syntax_evidence::Error<UseKey>>;
    static INVENTORY: std::sync::OnceLock<Inventory> = std::sync::OnceLock::new();
    INVENTORY
        .get_or_init(|| SyntaxEvidence::new(inventory(), []))
        .as_ref()
        .map_err(|_| CatalogError::InvalidReference)
}
pub(crate) fn project(
    catalog: &DefinitionCatalog,
    frames: &FrameBindings,
    abilities: &AbilityBindings,
) -> Result<SyntaxEvidence<UseKey>, CatalogError> {
    let carrier_hash = catalog.canonical_hash();
    if frames.catalog_hash != carrier_hash || abilities.catalog_hash != carrier_hash {
        return Err(CatalogError::InvalidReference);
    }
    Ok(project_uses(&frames.records, &abilities.records)?.bind(carrier_hash))
}

/// All source-use checks, without claiming a publication carrier identity.
pub(crate) fn project_uses(
    frames: &[crate::FrameBinding],
    abilities: &[crate::AbilityBinding],
) -> Result<CheckedSyntaxUses<UseKey>, CatalogError> {
    let inventory = checked_inventory()?;
    let mut uses = Vec::new();
    let mut occurrences = BTreeMap::new();
    for binding in abilities {
        inventory
            .check_identity(binding.syntax)
            .map_err(|_| CatalogError::InvalidReference)?;
        let source = &binding.subject;
        let (location, source_span) = match &source.context {
            None => ("definition".to_owned(), span(0, &source.source)?),
            Some(context) => (
                match context.subject {
                    AbilityContextSubject::VariableMaximum(_) => "variable.maximum",
                    AbilityContextSubject::VariableDefinition(_) => "variable.definition",
                }
                .to_owned(),
                span(context.source_start, &context.clause)?,
            ),
        };
        let key = UseKey::Ability {
            ability: source.ability,
            face_index: source.face_index,
            ordinal: source.ordinal,
            clause_index: source
                .context
                .as_ref()
                .map(|context| {
                    u32::try_from(context.clause_index).map_err(|_| CatalogError::Capacity)
                })
                .transpose()?,
            syntax_form: source.syntax_form.clone(),
            mechanic_id: source.mechanic_id.clone(),
            occurrence: next(&mut occurrences, source.ability)?,
        };
        uses.push((
            key,
            UnboundReceipt {
                syntax: binding.syntax.id.into(),
                location,
                span: source_span,
            },
        ));
    }
    let mut occurrences = BTreeMap::new();
    for binding in frames {
        inventory
            .check_identity(binding.syntax)
            .map_err(|_| CatalogError::InvalidReference)?;
        let owner = &binding.subject;
        let source = &owner.source;
        let key = UseKey::Frame {
            card: owner.card,
            face: owner.face,
            face_index: u32::try_from(source.face_index).map_err(|_| CatalogError::Capacity)?,
            clause_index: u32::try_from(source.clause_index).map_err(|_| CatalogError::Capacity)?,
            occurrence: next(
                &mut occurrences,
                (owner.card, owner.face, source.clause_index),
            )?,
        };
        uses.push((
            key,
            UnboundReceipt {
                syntax: binding.syntax.id.into(),
                location: frame_location(&source.subject),
                span: span(source.source_start, &source.clause)?,
            },
        ));
    }
    inventory
        .check_unbound_uses(uses)
        .map_err(|_| CatalogError::InvalidReference)
}
fn frame_location(subject: &FrameSyntaxSubject) -> String {
    match subject {
        FrameSyntaxSubject::Keyword(keyword) => format!("keyword.{keyword}"),
        FrameSyntaxSubject::KeywordMetadata(keyword) => format!("keyword-metadata.{keyword}"),
        FrameSyntaxSubject::CastingRestriction(value) => format!(
            "casting-restriction.{}",
            match value {
                CardCastingRestriction::DeclareBlockersStep => "declare-blockers",
                CardCastingRestriction::CombatBeforeBlockers => "combat-before-blockers",
                CardCastingRestriction::BeforeCombatDamage => "before-combat-damage",
                CardCastingRestriction::NoPermanentNamedOnBattlefield => "no-named-permanent",
                CardCastingRestriction::FlashIfTargetsControlledPermanent =>
                    "flash-if-targets-controlled-permanent",
                CardCastingRestriction::NoUntappedPermanentTargets =>
                    "no-untapped-permanent-targets",
                CardCastingRestriction::NoUntappedCreatureTargets => "no-untapped-creature-targets",
            }
        ),
        FrameSyntaxSubject::DeckRestriction(CardDeckRestriction::RequiresAnte) => {
            "deck-restriction.requires-ante".into()
        }
        FrameSyntaxSubject::DeckRestriction(CardDeckRestriction::CanBeCommander) => {
            "deck-restriction.can-be-commander".into()
        }
        FrameSyntaxSubject::DeckRestriction(CardDeckRestriction::UnlimitedCopies) => {
            "deck-restriction.unlimited-copies".into()
        }
        FrameSyntaxSubject::DeckRestriction(CardDeckRestriction::Partner(_)) => {
            "deck-restriction.partner".into()
        }
        FrameSyntaxSubject::DeckRestriction(CardDeckRestriction::CommanderPair(_)) => {
            "deck-restriction.commander-pair".into()
        }
        FrameSyntaxSubject::DeckRestriction(CardDeckRestriction::CommanderDeck(_)) => {
            "deck-restriction.commander-deck".into()
        }
        FrameSyntaxSubject::DeckRestriction(CardDeckRestriction::CopyLimit(_)) => {
            "deck-restriction.copy-limit".into()
        }
        // No card text states the lights, so no frame binds them.
        FrameSyntaxSubject::DeckRestriction(CardDeckRestriction::AttractionLights(_)) => {
            "deck-restriction.attraction-lights".into()
        }
        FrameSyntaxSubject::PartnerWith(_) => "deck-restriction.partner-with".into(),
        FrameSyntaxSubject::BestowCost => "cost.bestow".into(),
        FrameSyntaxSubject::BuybackCost => "cost.buyback".into(),
        FrameSyntaxSubject::KickerCost => "cost.kicker".into(),
        FrameSyntaxSubject::FlashbackCost => "cost.flashback".into(),
        FrameSyntaxSubject::HarmonizeCost => "cost.harmonize".into(),
        FrameSyntaxSubject::FreerunningCost => "cost.freerunning".into(),
        FrameSyntaxSubject::ProwlCost => "cost.prowl".into(),
        FrameSyntaxSubject::SpectacleCost => "cost.spectacle".into(),
        FrameSyntaxSubject::Mayhem => "permission.mayhem".into(),
        FrameSyntaxSubject::DisturbCost => "cost.disturb".into(),
        FrameSyntaxSubject::ConvertedCastCost => "cost.converted-cast".into(),
        FrameSyntaxSubject::SneakCost => "cost.sneak".into(),
        FrameSyntaxSubject::Gift => "permission.gift".into(),
        FrameSyntaxSubject::SpliceCost(index) => format!("cost.splice.{index}"),
        FrameSyntaxSubject::EscapeCost => "cost.escape".into(),
        FrameSyntaxSubject::EvokeCost => "cost.evoke".into(),
        FrameSyntaxSubject::MadnessCost => "cost.madness".into(),
        FrameSyntaxSubject::MiracleCost => "cost.miracle".into(),
        FrameSyntaxSubject::SuspendCost => "cost.suspend".into(),
        FrameSyntaxSubject::MutateCost => "cost.mutate".into(),
        FrameSyntaxSubject::MutateGraveyardPermission => "permission.mutate-graveyard".into(),
        FrameSyntaxSubject::GraveyardDiscardPermission => "permission.graveyard-discard".into(),
    }
}

#[cfg(test)]
#[path = "syntax_evidence_tests.rs"]
mod tests;
