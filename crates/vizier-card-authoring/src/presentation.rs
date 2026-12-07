use crate::AuthoringError;
use serde::Serialize;
use vizier_content_magic::{
    ColorSet, DefinitionCatalog, FaceDefinition, LocalCardId, ManaColor, NumberExpr, NumberStyle,
    NumberToken, ReminderPolicy, RulesTextCoverageError, RulesTextRenderer, RulesTextToken,
    SemanticRegistry, mana_symbol_text,
};
use vizier_content_magic_compiler::CatalogCompilationError;

#[derive(Debug, Serialize)]
pub struct AuthoredDefinition {
    pub local_id: LocalCardId,
    pub definition: u32,
    pub default_face: u32,
    pub color_identity: Vec<&'static str>,
    pub faces: Vec<AuthoredFace>,
}

#[derive(Debug, Serialize)]
pub struct AuthoredFace {
    pub definition: u32,
    pub canonical_text: String,
    pub name: String,
    pub mana_symbols: Vec<String>,
    /// Printed face value for catalog search (X is zero outside the stack).
    pub mana_value: i64,
    pub colors: Vec<&'static str>,
    pub color_indicator: Option<Vec<&'static str>>,
    pub supertypes: Vec<String>,
    pub card_types: Vec<String>,
    pub subtypes: Vec<String>,
    pub power: Option<String>,
    pub toughness: Option<String>,
    pub loyalty: Option<String>,
    pub defense: Option<String>,
}

pub(super) fn definitions(
    catalog: &DefinitionCatalog,
) -> Result<Vec<AuthoredDefinition>, AuthoringError> {
    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
    catalog
        .cards
        .iter()
        .filter_map(|card| card.local_id.as_ref().map(|local| (card, local)))
        .map(|(card, local)| {
            let faces = card
                .faces
                .iter()
                .map(|face| {
                    let report = renderer.render_face(card.id, *face);
                    if !report.is_complete() {
                        return Err(AuthoringError::Compilation(
                            CatalogCompilationError::RulesText(RulesTextCoverageError {
                                errors: report.errors,
                            }),
                        ));
                    }
                    let definition = catalog
                        .face(*face)
                        .ok_or(AuthoringError::PresentationReference)?;
                    authored_face(
                        catalog,
                        definition,
                        report
                            .plain_text(catalog)
                            .map_err(AuthoringError::Rendering)?,
                    )
                })
                .collect::<Result<_, AuthoringError>>()?;
            Ok(AuthoredDefinition {
                local_id: local.clone(),
                definition: card.id.index(),
                default_face: card.default_face.index(),
                color_identity: colors(card.color_identity),
                faces,
            })
        })
        .collect()
}

/// Every constructible card is rebound by logical identity after composition.
/// Official identities remain Oracle UUIDs; local revisions never occupy that field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CardReference {
    Oracle { oracle_id: String },
    Local { local_id: LocalCardId },
}
#[derive(Debug, Clone, Serialize)]
pub struct CatalogReference {
    pub reference: CardReference,
    pub definition: u32,
    pub name: String,
}

pub(super) fn references(
    catalog: &DefinitionCatalog,
) -> Result<Vec<CatalogReference>, AuthoringError> {
    catalog
        .cards
        .iter()
        .map(|card| {
            Ok(CatalogReference {
                reference: if let Some(local_id) = &card.local_id {
                    CardReference::Local {
                        local_id: local_id.clone(),
                    }
                } else {
                    CardReference::Oracle {
                        oracle_id: card.oracle_id.clone(),
                    }
                },
                definition: card.id.index(),
                name: registry_name(&catalog.registries.card_names, card.name)?,
            })
        })
        .collect()
}

fn authored_face(
    catalog: &DefinitionCatalog,
    face: &FaceDefinition,
    canonical_text: String,
) -> Result<AuthoredFace, AuthoringError> {
    let cost = catalog
        .cost(face.mana_cost)
        .ok_or(AuthoringError::PresentationReference)?;
    Ok(AuthoredFace {
        definition: face.id.index(),
        canonical_text,
        name: registry_name(&catalog.registries.card_names, face.name)?,
        mana_value: catalog
            .face_mana_value(face.id, 0)
            .ok_or(AuthoringError::PresentationReference)?,
        mana_symbols: cost
            .symbols
            .iter()
            .map(|symbol| {
                let text = mana_symbol_text(symbol);
                text[1..text.len() - 1].to_owned()
            })
            .collect(),
        colors: colors(
            vizier_magic::state::printed_face_colors(catalog, face.id)
                .map_err(|_| AuthoringError::PresentationReference)?,
        ),
        color_indicator: face.color_indicator.map(colors),
        supertypes: face
            .type_line
            .supertypes
            .iter()
            .map(|id| registry_name(&catalog.registries.supertypes, *id))
            .collect::<Result<_, _>>()?,
        card_types: face
            .type_line
            .card_types
            .iter()
            .map(|id| registry_name(&catalog.registries.card_types, *id))
            .collect::<Result<_, _>>()?,
        subtypes: face
            .type_line
            .subtypes
            .iter()
            .map(|id| registry_name(&catalog.registries.subtypes, *id))
            .collect::<Result<_, _>>()?,
        power: number(catalog, face.power.as_ref())?,
        toughness: number(catalog, face.toughness.as_ref())?,
        loyalty: number(catalog, face.loyalty.as_ref())?,
        defense: number(catalog, face.defense.as_ref())?,
    })
}
fn registry_name<K>(
    registry: &SemanticRegistry<K>,
    id: vizier_core::DenseId<K>,
) -> Result<String, AuthoringError> {
    registry
        .get(id)
        .map(|entry| entry.external_id.clone())
        .ok_or(AuthoringError::PresentationReference)
}
fn number(
    catalog: &DefinitionCatalog,
    value: Option<&NumberExpr>,
) -> Result<Option<String>, AuthoringError> {
    value
        .map(|expression| {
            RulesTextToken::Number(NumberToken {
                expression: expression.clone(),
                style: NumberStyle::Digits,
            })
            .plain_text(catalog)
            .map_err(AuthoringError::Rendering)
        })
        .transpose()
}
fn colors(value: ColorSet) -> Vec<&'static str> {
    [
        (ManaColor::White, "W"),
        (ManaColor::Blue, "U"),
        (ManaColor::Black, "B"),
        (ManaColor::Red, "R"),
        (ManaColor::Green, "G"),
    ]
    .into_iter()
    .filter_map(|(color, name)| value.contains(color).then_some(name))
    .collect()
}
