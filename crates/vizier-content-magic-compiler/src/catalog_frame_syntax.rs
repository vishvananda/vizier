//! Cold frame provenance, resolved only after full catalog admission.
use crate::{
    AdditionalCostDefinition, CardDefId, CatalogError, CompiledCard, DefinitionCatalog, FaceDefId,
    FrameSource, FrameSyntax, FrameSyntaxSubject, LocalCardId, ManaCostExpr,
};
use vizier_content_text::syntax::Registered;
use vizier_content_text::syntax_binding::{SyntaxBinding, bind_registered};
use vizier_core::Hash256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameSubject {
    pub card: CardDefId,
    /// Source face; card-wide subjects still resolve against the owning card.
    pub face: FaceDefId,
    pub source: FrameSource,
}
/// Exact admitted field values; cost references are resolved, not hashed as IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameDefinition {
    Keyword(String),
    KeywordMetadata(String),
    CastingRestriction(crate::CardCastingRestriction),
    DeckRestriction(crate::CardDeckRestriction),
    Mana(ManaCostExpr),
    Kicker(crate::KickerCost<ManaCostExpr>),
    Mayhem(Option<ManaCostExpr>),
    Gift(crate::GiftKind),
    Splice {
        mana: ManaCostExpr,
        additional: Vec<AdditionalCostDefinition>,
        qualification: crate::compiler_splice::SpliceQualificationSpec,
    },
    Buyback {
        mana: ManaCostExpr,
        additional: Vec<AdditionalCostDefinition>,
    },
    Escape {
        mana: ManaCostExpr,
        exile_count: u16,
    },
    Evoke {
        mana: ManaCostExpr,
        additional: Vec<AdditionalCostDefinition>,
    },
    Suspend {
        mana: ManaCostExpr,
        time_counters: u32,
    },
    MutateGraveyardPermission(bool),
    GraveyardDiscardPermission(vizier_content_magic::GraveyardDiscard),
    Freerunning {
        mana: ManaCostExpr,
        additional: Vec<AdditionalCostDefinition>,
    },
    /// A flashback cost with parts other than mana.
    Flashback {
        mana: ManaCostExpr,
        additional: Vec<AdditionalCostDefinition>,
    },
}
pub type FrameBinding = SyntaxBinding<FrameSubject, FrameDefinition>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameBindings {
    /// Actual admitted graph identity, independent of a caller's overlay hash.
    pub catalog_hash: Hash256,
    pub records: Vec<FrameBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingFrame {
    oracle_id: String,
    local_id: Option<LocalCardId>,
    source: FrameSyntax,
    expected: ExpectedFrame,
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum ExpectedFrame {
    Ready(FrameDefinition),
    PartnerWith(String),
    Buyback(crate::compiler_buyback::BuybackSpec),
    Flashback(ManaCostExpr, Vec<crate::AdditionalCostSpec>),
    Freerunning(ManaCostExpr, Vec<crate::AdditionalCostSpec>),
    Splice(crate::compiler_splice::SpliceSpec),
}

impl PendingFrame {
    pub(crate) fn source(&self) -> &FrameSyntax {
        &self.source
    }
}

pub(crate) fn prepare(cards: &[CompiledCard]) -> Result<Vec<PendingFrame>, CatalogError> {
    cards
        .iter()
        .flat_map(|card| card.frame_syntax.iter().map(move |source| (card, source)))
        .map(|(card, source)| capture(&card.card, &card.kicker_costs, source))
        .collect()
}

/// Capture the typed field once through the same owner used by catalog linking.
pub(crate) fn capture(
    card: &crate::NormalizedCard,
    kicker_costs: &[Option<crate::KickerCost<ManaCostExpr>>],
    source: &FrameSyntax,
) -> Result<PendingFrame, CatalogError> {
    let value = source.value();
    let face = card
        .faces
        .get(value.face_index)
        .ok_or(CatalogError::InvalidReference)?;
    let typed_mana =
        |cost: &Option<ManaCostExpr>| cost.clone().ok_or(CatalogError::InvalidReference);
    let expected = match value.subject {
        FrameSyntaxSubject::Keyword(ref keyword) => {
            if !card.keywords.contains(keyword) {
                return Err(CatalogError::InvalidReference);
            }
            ExpectedFrame::Ready(FrameDefinition::Keyword(keyword.clone()))
        }
        FrameSyntaxSubject::KeywordMetadata(ref keyword) => {
            if !card.keywords.contains(keyword) {
                return Err(CatalogError::InvalidReference);
            }
            ExpectedFrame::Ready(FrameDefinition::KeywordMetadata(keyword.clone()))
        }
        FrameSyntaxSubject::CastingRestriction(restriction) => {
            if !card.casting_restrictions.contains(&restriction) {
                return Err(CatalogError::InvalidReference);
            }
            ExpectedFrame::Ready(FrameDefinition::CastingRestriction(restriction))
        }
        FrameSyntaxSubject::DeckRestriction(restriction) => {
            if !card.deck_restrictions.contains(&restriction) {
                return Err(CatalogError::InvalidReference);
            }
            ExpectedFrame::Ready(FrameDefinition::DeckRestriction(restriction))
        }
        FrameSyntaxSubject::Gift => ExpectedFrame::Ready(FrameDefinition::Gift(
            face.gift.ok_or(CatalogError::InvalidReference)?,
        )),
        FrameSyntaxSubject::BestowCost => {
            ExpectedFrame::Ready(FrameDefinition::Mana(typed_mana(&face.bestow_cost)?))
        }
        FrameSyntaxSubject::BuybackCost => {
            ExpectedFrame::Buyback(face.buyback.clone().ok_or(CatalogError::InvalidReference)?)
        }
        FrameSyntaxSubject::KickerCost => ExpectedFrame::Ready(FrameDefinition::Kicker(
            kicker_costs
                .get(value.face_index)
                .and_then(Option::as_ref)
                .cloned()
                .ok_or(CatalogError::InvalidReference)?,
        )),
        FrameSyntaxSubject::FreerunningCost => {
            let mana = typed_mana(&face.freerunning_cost)?;
            if face.freerunning_additional_costs.is_empty() {
                ExpectedFrame::Ready(FrameDefinition::Mana(mana))
            } else {
                ExpectedFrame::Freerunning(mana, face.freerunning_additional_costs.clone())
            }
        }
        FrameSyntaxSubject::ProwlCost => {
            ExpectedFrame::Ready(FrameDefinition::Mana(typed_mana(&face.prowl_cost)?))
        }
        FrameSyntaxSubject::SpectacleCost => {
            ExpectedFrame::Ready(FrameDefinition::Mana(typed_mana(&face.spectacle_cost)?))
        }
        FrameSyntaxSubject::Mayhem => ExpectedFrame::Ready(FrameDefinition::Mayhem(
            face.mayhem
                .as_ref()
                .ok_or(CatalogError::InvalidReference)?
                .mana_cost
                .clone(),
        )),
        FrameSyntaxSubject::FlashbackCost => {
            let mana = typed_mana(&face.flashback_cost)?;
            if face.flashback_additional_costs.is_empty() {
                ExpectedFrame::Ready(FrameDefinition::Mana(mana))
            } else {
                ExpectedFrame::Flashback(mana, face.flashback_additional_costs.clone())
            }
        }
        FrameSyntaxSubject::HarmonizeCost => {
            ExpectedFrame::Ready(FrameDefinition::Mana(typed_mana(&face.harmonize_cost)?))
        }
        FrameSyntaxSubject::DisturbCost => {
            ExpectedFrame::Ready(FrameDefinition::Mana(typed_mana(&face.disturb_cost)?))
        }
        FrameSyntaxSubject::ConvertedCastCost => ExpectedFrame::Ready(FrameDefinition::Mana(
            typed_mana(&face.converted_cast_cost)?,
        )),
        FrameSyntaxSubject::SneakCost => {
            ExpectedFrame::Ready(FrameDefinition::Mana(typed_mana(&face.sneak_cost)?))
        }
        FrameSyntaxSubject::SpliceCost(index) => {
            let splice = face
                .splice
                .get(index)
                .ok_or(CatalogError::InvalidReference)?;
            ExpectedFrame::Splice(splice.clone())
        }
        FrameSyntaxSubject::EscapeCost => {
            let escape = face.escape.as_ref().ok_or(CatalogError::InvalidReference)?;
            ExpectedFrame::Ready(FrameDefinition::Escape {
                mana: escape.mana_cost.clone(),
                exile_count: escape.exile_count,
            })
        }
        FrameSyntaxSubject::MiracleCost => {
            ExpectedFrame::Ready(FrameDefinition::Mana(typed_mana(&face.miracle_cost)?))
        }
        FrameSyntaxSubject::MadnessCost => {
            ExpectedFrame::Ready(FrameDefinition::Mana(typed_mana(&face.madness_cost)?))
        }
        FrameSyntaxSubject::EvokeCost => ExpectedFrame::Ready(FrameDefinition::Evoke {
            mana: typed_mana(&face.evoke_cost)?,
            additional: face
                .evoke_exile_color
                .map(|color| {
                    vec![AdditionalCostDefinition::ExileCardFromHand {
                        color: Some(color),
                        mana_value_x: false,
                        count: 1,
                    }]
                })
                .unwrap_or_default(),
        }),
        FrameSyntaxSubject::SuspendCost => {
            let suspend = face
                .suspend
                .as_ref()
                .ok_or(CatalogError::InvalidReference)?;
            ExpectedFrame::Ready(FrameDefinition::Suspend {
                mana: suspend.mana_cost.clone(),
                time_counters: suspend.time_counters,
            })
        }
        FrameSyntaxSubject::MutateCost => ExpectedFrame::Ready(FrameDefinition::Mana(
            face.mutate
                .as_ref()
                .ok_or(CatalogError::InvalidReference)?
                .mana_cost
                .clone(),
        )),
        FrameSyntaxSubject::MutateGraveyardPermission => {
            let permission = face.mutate.as_ref().is_some_and(|spec| spec.from_graveyard);
            if !permission {
                return Err(CatalogError::InvalidReference);
            }
            ExpectedFrame::Ready(FrameDefinition::MutateGraveyardPermission(permission))
        }
        FrameSyntaxSubject::GraveyardDiscardPermission => {
            let permission = face
                .graveyard_discard_permission
                .ok_or(CatalogError::InvalidReference)?;
            ExpectedFrame::Ready(FrameDefinition::GraveyardDiscardPermission(permission))
        }
        FrameSyntaxSubject::PartnerWith(ref partner) => {
            if card.partner_with.as_ref() != Some(partner) {
                return Err(CatalogError::InvalidReference);
            }
            ExpectedFrame::PartnerWith(partner.clone())
        }
    };
    Ok(PendingFrame {
        oracle_id: card.oracle_id.clone(),
        local_id: card.local_id.clone(),
        source: source.clone(),
        expected,
    })
}

pub(crate) fn bind(
    pending: Vec<PendingFrame>,
    catalog: &DefinitionCatalog,
) -> Result<FrameBindings, CatalogError> {
    Ok(FrameBindings {
        records: bind_records(pending, catalog)?,
        catalog_hash: catalog.canonical_hash(),
    })
}

pub(crate) fn bind_records(
    pending: Vec<PendingFrame>,
    catalog: &DefinitionCatalog,
) -> Result<Vec<FrameBinding>, CatalogError> {
    let sources = pending
        .into_iter()
        .map(|pending| locate(pending, catalog))
        .collect::<Result<Vec<_>, _>>()?;
    bind_registered(sources, |subject| project(catalog, subject))
        .map_err(|_| CatalogError::InvalidReference)
}

fn locate(
    pending: PendingFrame,
    catalog: &DefinitionCatalog,
) -> Result<Registered<(FrameSubject, FrameDefinition)>, CatalogError> {
    let card = match pending.local_id.as_ref() {
        Some(local) => catalog.id_for_local(local),
        None => catalog.id_for_oracle(&pending.oracle_id),
    }
    .ok_or(CatalogError::InvalidReference)?;
    let face = *catalog
        .card(card)
        .and_then(|card| card.faces.get(pending.source.value().face_index))
        .ok_or(CatalogError::InvalidReference)?;
    let definition = match pending.expected {
        ExpectedFrame::Ready(value) => value,
        ExpectedFrame::Freerunning(mana, additional) => FrameDefinition::Freerunning {
            mana,
            additional: crate::catalog_builder::lower_additional_costs(
                &additional,
                &catalog.registries,
            )?,
        },
        ExpectedFrame::Flashback(mana, additional) => FrameDefinition::Flashback {
            mana,
            additional: crate::catalog_builder::lower_additional_costs(
                &additional,
                &catalog.registries,
            )?,
        },
        ExpectedFrame::PartnerWith(partner) => FrameDefinition::DeckRestriction(
            partner_with(catalog, &partner).ok_or(CatalogError::InvalidReference)?,
        ),
        ExpectedFrame::Splice(spec) => FrameDefinition::Splice {
            mana: spec.mana_cost.clone(),
            qualification: spec.qualification,
            additional: crate::catalog_builder::lower_additional_costs(
                &spec.additional_costs,
                &catalog.registries,
            )?,
        },
        ExpectedFrame::Buyback(spec) => FrameDefinition::Buyback {
            mana: spec.mana_cost,
            additional: crate::catalog_builder::lower_additional_costs(
                &spec.additional_costs,
                &catalog.registries,
            )?,
        },
    };
    Ok(pending
        .source
        .map(|source| (FrameSubject { card, face, source }, definition)))
}
fn project(catalog: &DefinitionCatalog, subject: &FrameSubject) -> Option<FrameDefinition> {
    let face = catalog.face(subject.face)?;
    if face.card != subject.card
        || catalog
            .card(subject.card)?
            .faces
            .get(subject.source.face_index)
            != Some(&subject.face)
    {
        return None;
    }
    let mana = |id| catalog.cost(id).cloned();
    Some(match subject.source.subject {
        FrameSyntaxSubject::Keyword(ref keyword) => {
            let id = catalog.registries.keywords.id_for(keyword)?;
            if !catalog.card(subject.card)?.keywords.contains(&id) || !face.keywords.contains(&id) {
                return None;
            }
            FrameDefinition::Keyword(catalog.registries.keywords.get(id)?.external_id.clone())
        }
        FrameSyntaxSubject::KeywordMetadata(ref keyword) => {
            let id = catalog.registries.keywords.id_for(keyword)?;
            if !catalog.card(subject.card)?.keywords.contains(&id) {
                return None;
            }
            FrameDefinition::KeywordMetadata(
                catalog.registries.keywords.get(id)?.external_id.clone(),
            )
        }
        FrameSyntaxSubject::CastingRestriction(restriction) => catalog
            .card(subject.card)?
            .casting_restrictions
            .get(&restriction)
            .copied()
            .map(FrameDefinition::CastingRestriction)?,
        FrameSyntaxSubject::DeckRestriction(restriction) => catalog
            .card(subject.card)?
            .deck_restrictions
            .get(&restriction)
            .copied()
            .map(FrameDefinition::DeckRestriction)?,
        FrameSyntaxSubject::Gift => FrameDefinition::Gift(face.gift?),
        FrameSyntaxSubject::BestowCost => FrameDefinition::Mana(mana(face.bestow_cost?)?),
        FrameSyntaxSubject::KickerCost => {
            let cost = face.kicker_cost?;
            FrameDefinition::Kicker(crate::KickerCost {
                mana_cost: mana(cost.mana_cost)?,
                repeatable: cost.repeatable,
                second: match cost.second {
                    Some(second) => Some(mana(second)?),
                    None => None,
                },
            })
        }
        FrameSyntaxSubject::FreerunningCost if face.freerunning_additional_costs.is_empty() => {
            FrameDefinition::Mana(mana(face.freerunning_cost?)?)
        }
        FrameSyntaxSubject::FreerunningCost => FrameDefinition::Freerunning {
            mana: mana(face.freerunning_cost?)?,
            additional: face.freerunning_additional_costs.clone(),
        },
        FrameSyntaxSubject::ProwlCost => FrameDefinition::Mana(mana(face.prowl_cost?)?),
        FrameSyntaxSubject::SpectacleCost => FrameDefinition::Mana(mana(face.spectacle_cost?)?),
        FrameSyntaxSubject::Mayhem => FrameDefinition::Mayhem(match face.mayhem.as_ref()?.cost {
            Some(cost) => Some(mana(cost)?),
            None => None,
        }),
        FrameSyntaxSubject::FlashbackCost if face.flashback_additional_costs.is_empty() => {
            FrameDefinition::Mana(mana(face.flashback_cost?)?)
        }
        FrameSyntaxSubject::FlashbackCost => FrameDefinition::Flashback {
            mana: mana(face.flashback_cost?)?,
            additional: face.flashback_additional_costs.clone(),
        },
        FrameSyntaxSubject::HarmonizeCost => FrameDefinition::Mana(mana(face.harmonize_cost?)?),
        FrameSyntaxSubject::DisturbCost => FrameDefinition::Mana(mana(face.disturb_cost?)?),
        FrameSyntaxSubject::ConvertedCastCost => {
            FrameDefinition::Mana(mana(face.converted_cast_cost?)?)
        }
        FrameSyntaxSubject::SneakCost => FrameDefinition::Mana(mana(face.sneak_cost?)?),
        FrameSyntaxSubject::SpliceCost(index) => project_splice(catalog, face.splice.get(index)?)?,
        FrameSyntaxSubject::MadnessCost => FrameDefinition::Mana(mana(face.madness_cost?)?),
        FrameSyntaxSubject::MiracleCost => FrameDefinition::Mana(mana(face.miracle_cost?)?),
        FrameSyntaxSubject::EvokeCost => FrameDefinition::Evoke {
            mana: mana(face.evoke_cost?)?,
            additional: face.evoke_additional_costs.clone(),
        },
        FrameSyntaxSubject::SuspendCost => {
            let suspend = face.suspend?;
            FrameDefinition::Suspend {
                mana: mana(suspend.cost)?,
                time_counters: suspend.time_counters,
            }
        }
        FrameSyntaxSubject::MutateCost => FrameDefinition::Mana(mana(face.mutate?.cost)?),
        FrameSyntaxSubject::BuybackCost => {
            let buyback = face.buyback.as_ref()?;
            FrameDefinition::Buyback {
                mana: mana(buyback.mana_cost)?,
                additional: buyback.additional_costs.clone(),
            }
        }
        FrameSyntaxSubject::EscapeCost => {
            let escape = face.escape.as_ref()?;
            FrameDefinition::Escape {
                mana: mana(escape.cost)?,
                exile_count: escape.exile_count,
            }
        }
        FrameSyntaxSubject::MutateGraveyardPermission => {
            FrameDefinition::MutateGraveyardPermission(face.mutate?.from_graveyard)
        }
        FrameSyntaxSubject::GraveyardDiscardPermission => {
            FrameDefinition::GraveyardDiscardPermission(face.graveyard_discard_permission?)
        }
        FrameSyntaxSubject::PartnerWith(ref partner) => catalog
            .card(subject.card)?
            .deck_restrictions
            .get(&partner_with(catalog, partner)?)
            .copied()
            .map(FrameDefinition::DeckRestriction)?,
    })
}
fn partner_with(catalog: &DefinitionCatalog, partner: &str) -> Option<crate::CardDeckRestriction> {
    Some(crate::CardDeckRestriction::Partner(
        crate::PartnerAbility::With(catalog.registries.card_names.id_for(partner)?),
    ))
}
fn project_splice(
    catalog: &DefinitionCatalog,
    splice: &crate::SpliceDefinition,
) -> Option<FrameDefinition> {
    use crate::compiler_splice::SpliceQualificationSpec;
    let qualification = match &splice.qualification {
        crate::SpliceQualification::CardTypes(types) => SpliceQualificationSpec::CardTypes(
            types
                .iter()
                .map(|id| {
                    catalog
                        .registries
                        .card_types
                        .get(*id)
                        .map(|value| value.external_id.clone())
                })
                .collect::<Option<Vec<_>>>()?,
        ),
        crate::SpliceQualification::Subtype(subtype) => SpliceQualificationSpec::Subtype(
            catalog
                .registries
                .subtypes
                .get(*subtype)?
                .external_id
                .clone(),
        ),
    };
    Some(FrameDefinition::Splice {
        mana: catalog.cost(splice.cost)?.clone(),
        additional: splice.additional_costs.clone(),
        qualification,
    })
}
#[cfg(test)]
#[path = "catalog_frame_syntax_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "catalog_keyword_frame_syntax_tests.rs"]
mod keyword_tests;

#[cfg(test)]
#[path = "catalog_restriction_syntax_tests.rs"]
mod restriction_tests;

#[cfg(test)]
#[path = "catalog_keyword_metadata_tests.rs"]
mod keyword_metadata_tests;

#[cfg(test)]
#[path = "catalog_parameterized_keyword_tests.rs"]
mod parameterized_keyword_tests;
