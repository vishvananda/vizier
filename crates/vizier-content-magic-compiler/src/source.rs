use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{ComponentKind, ExpansionCode, Layout};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CardSource {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub oracle_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_id: Option<crate::LocalCardId>,
    pub name: String,
    #[serde(default)]
    pub original_set_codes: Vec<String>,
    pub layout: String,
    #[serde(default)]
    pub mana_cost: Option<String>,
    #[serde(default)]
    pub type_line: Option<String>,
    #[serde(default)]
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub power: Option<String>,
    #[serde(default)]
    pub toughness: Option<String>,
    #[serde(default)]
    pub loyalty: Option<String>,
    #[serde(default)]
    pub defense: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub produced_mana: Option<Vec<String>>,
    #[serde(default)]
    pub colors: Option<Vec<String>>,
    #[serde(default)]
    pub color_identity: Option<Vec<String>>,
    #[serde(default)]
    pub color_indicator: Option<Vec<String>>,
    #[serde(default)]
    pub games: Vec<String>,
    #[serde(default)]
    pub set: Option<String>,
    #[serde(default)]
    pub collector_number: Option<String>,
    #[serde(default)]
    pub scryfall_uri: Option<String>,
    #[serde(default)]
    pub all_parts: Vec<CardComponentSource>,
    #[serde(default)]
    pub card_faces: Vec<CardFaceSource>,
    /// For an Attraction, each set of lit numbers that one of its printings
    /// shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attraction_light_sets: Vec<Vec<u8>>,
    #[serde(flatten)]
    pub audit_sidecar: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CardFaceSource {
    #[serde(default)]
    pub oracle_id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub mana_cost: Option<String>,
    #[serde(default)]
    pub type_line: Option<String>,
    #[serde(default)]
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub power: Option<String>,
    #[serde(default)]
    pub toughness: Option<String>,
    #[serde(default)]
    pub loyalty: Option<String>,
    #[serde(default)]
    pub defense: Option<String>,
    #[serde(default)]
    pub colors: Option<Vec<String>>,
    #[serde(default)]
    pub color_indicator: Option<Vec<String>>,
    #[serde(default)]
    pub produced_mana: Option<Vec<String>>,
    #[serde(flatten)]
    pub audit_sidecar: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CardComponentSource {
    pub id: String,
    pub component: String,
    pub name: String,
    pub type_line: String,
    #[serde(default)]
    pub uri: Option<String>,
    #[serde(flatten)]
    pub audit_sidecar: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeLine {
    pub supertypes: Vec<String>,
    pub card_types: Vec<String>,
    pub subtypes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedFace {
    pub gift: Option<vizier_content_magic::GiftKind>,
    pub oracle_id: Option<String>,
    pub name: String,
    pub mana_symbols: Vec<String>,
    /// Kicker cost components other than mana (rule 702.33a). Node lowering
    /// sets them beside the face's kicker cost.
    pub kicker_additional_costs: Vec<crate::AdditionalCostSpec>,
    /// Printed bestow alternative cost for the Aura form of this face.
    pub bestow_cost: Option<vizier_content_magic::ManaCostExpr>,
    /// Printed evoke alternative mana cost, or zero alongside a nonmana cost.
    pub evoke_cost: Option<vizier_content_magic::ManaCostExpr>,
    pub evoke_exile_color: Option<vizier_content_magic::ManaColor>,
    /// Printed sneak alternative mana cost.
    pub sneak_cost: Option<vizier_content_magic::ManaCostExpr>,
    /// Printed flashback alternative cost, when this face has flashback.
    pub flashback_cost: Option<vizier_content_magic::ManaCostExpr>,
    /// The parts of the flashback cost that are not mana.
    pub flashback_additional_costs: Vec<crate::AdditionalCostSpec>,
    /// CR 702.180 alternative cost, with an optional creature tap reduction.
    pub harmonize_cost: Option<vizier_content_magic::ManaCostExpr>,
    pub mayhem: Option<crate::compiler_mayhem::MayhemSpec>,
    pub freerunning_cost: Option<vizier_content_magic::ManaCostExpr>,
    pub freerunning_additional_costs: Vec<crate::AdditionalCostSpec>,
    pub prowl_cost: Option<vizier_content_magic::ManaCostExpr>,
    pub spectacle_cost: Option<vizier_content_magic::ManaCostExpr>,
    /// Alternative mana cost for casting this transforming card from the graveyard.
    pub disturb_cost: Option<vizier_content_magic::ManaCostExpr>,
    /// Printed cost for casting the back face under an existing permission.
    pub converted_cast_cost: Option<vizier_content_magic::ManaCostExpr>,
    pub escape: Option<crate::compiler_escape::EscapeSpec>,
    /// Printed suspend count and special-action mana cost.
    pub suspend: Option<SuspendSpec>,
    /// Printed madness alternative cost, when this face has madness.
    pub madness_cost: Option<vizier_content_magic::ManaCostExpr>,
    /// Printed miracle alternative cost (CR 702.94); its reveal grants casting.
    pub miracle_cost: Option<vizier_content_magic::ManaCostExpr>,
    /// Additional discard cost that permits casting this card from its graveyard.
    pub graveyard_discard_permission: Option<vizier_content_magic::GraveyardDiscard>,
    pub buyback: Option<crate::compiler_buyback::BuybackSpec>,
    /// Mutate cost and permission parsed from Oracle text.
    pub mutate: Option<MutateSpec>,
    pub splice: Vec<crate::compiler_splice::SpliceSpec>,
    pub type_line: TypeLine,
    pub oracle_text: String,
    pub power: Option<String>,
    pub toughness: Option<String>,
    pub loyalty: Option<String>,
    pub defense: Option<String>,
    pub colors: Option<Vec<String>>,
    pub color_indicator: Option<Vec<String>>,
    pub produced_mana: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutateSpec {
    pub mana_cost: vizier_content_magic::ManaCostExpr,
    pub from_graveyard: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuspendSpec {
    pub time_counters: u32,
    pub mana_cost: vizier_content_magic::ManaCostExpr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentRelation {
    pub external_id: String,
    pub kind: ComponentKind,
    pub name: String,
    pub type_line: String,
    pub source_uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintingFacts {
    pub source_schema_version: u32,
    pub printing_id: Option<String>,
    pub set_code: Option<String>,
    pub collector_number: Option<String>,
    pub games: Vec<String>,
    pub source_uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedCard {
    pub oracle_id: String,
    pub local_id: Option<crate::LocalCardId>,
    pub name: String,
    pub original_set_codes: Vec<ExpansionCode>,
    pub layout: Layout,
    pub faces: Vec<NormalizedFace>,
    pub keywords: Vec<String>,
    pub produced_mana: Option<Vec<String>>,
    pub color_identity: Option<Vec<String>>,
    pub components: Vec<ComponentRelation>,
    pub printing: PrintingFacts,
    pub unconsumed_source_keys: Vec<String>,
    pub deck_restrictions: BTreeSet<crate::CardDeckRestriction>,
    /// The card that "Partner with" names (rule 702.124j). The catalog
    /// resolves it to a card name in the card's deck restrictions.
    pub partner_with: Option<String>,
    pub casting_restrictions: BTreeSet<crate::CardCastingRestriction>,
    /// Printed room arrows paired with effects taken from the Oracle text.
    pub dungeon: Option<crate::source_dungeon::NormalizedDungeon>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalizeErrorKind {
    InvalidColorSymbol,
    InvalidComponentId,
    InvalidFaceOracleId,
    InvalidDungeonGeometry,
    InvalidManaCost,
    InvalidManaSymbol,
    InvalidOracleId,
    InvalidExpansionCode,
    MissingName,
    MissingTypeLine,
    UnknownComponentKind,
    UnknownLayout,
}

impl NormalizeErrorKind {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidColorSymbol => "invalid_color_symbol",
            Self::InvalidComponentId => "invalid_component_id",
            Self::InvalidFaceOracleId => "invalid_face_oracle_id",
            Self::InvalidDungeonGeometry => "invalid_dungeon_geometry",
            Self::InvalidManaCost => "invalid_mana_cost",
            Self::InvalidManaSymbol => "invalid_mana_symbol",
            Self::InvalidOracleId => "invalid_oracle_id",
            Self::InvalidExpansionCode => "invalid_expansion_code",
            Self::MissingName => "missing_name",
            Self::MissingTypeLine => "missing_type_line",
            Self::UnknownComponentKind => "unknown_component_kind",
            Self::UnknownLayout => "unknown_layout",
        }
    }
}

impl fmt::Display for NormalizeErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for NormalizeErrorKind {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizeError {
    pub kind: NormalizeErrorKind,
    pub detail: String,
}

impl NormalizeError {
    fn new(kind: NormalizeErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.kind.code()
    }
}

impl fmt::Display for NormalizeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for NormalizeError {}

/// Validates structured source fields and builds a normalized card.
///
/// # Errors
///
/// Returns a stable error for malformed identity, layout, required face data,
/// or mana syntax.
pub fn normalize(source: CardSource) -> Result<NormalizedCard, NormalizeError> {
    normalize_source(source, false)
}

#[cfg(feature = "oracle-grammar")]
pub(crate) fn normalize_for_grammar(source: CardSource) -> Result<NormalizedCard, NormalizeError> {
    normalize_source(source, true)
}

fn normalize_source(
    mut source: CardSource,
    dungeon_geometry_from_ast: bool,
) -> Result<NormalizedCard, NormalizeError> {
    if crate::card_identity(&source.oracle_id, source.local_id.as_ref()).is_none() {
        return Err(NormalizeError::new(
            NormalizeErrorKind::InvalidOracleId,
            "use either a lowercase Oracle UUID or a valid local card namespace, card UUID and positive revision",
        ));
    }
    if source.local_id.is_some()
        && (source.id.is_some()
            || source
                .card_faces
                .iter()
                .any(|face| face.oracle_id.is_some())
            || !source.all_parts.is_empty())
    {
        return Err(NormalizeError::new(
            NormalizeErrorKind::InvalidOracleId,
            "local cards cannot claim an official printing, face Oracle ID or source component identity",
        ));
    }
    let layout = parse_layout(&source.layout)?;
    let original_set_codes = normalize_expansion_codes(&source.original_set_codes)?;
    let dungeon_geometry = source.audit_sidecar.remove("dungeon_geometry");
    let mut unconsumed_source_keys: Vec<_> = source.audit_sidecar.into_keys().collect();
    for (face_index, face) in source.card_faces.iter().enumerate() {
        unconsumed_source_keys.extend(
            face.audit_sidecar
                .keys()
                .map(|key| format!("card_faces[{face_index}].{key}")),
        );
    }
    for (component_index, component) in source.all_parts.iter().enumerate() {
        unconsumed_source_keys.extend(
            component
                .audit_sidecar
                .keys()
                .map(|key| format!("all_parts[{component_index}].{key}")),
        );
    }
    unconsumed_source_keys.sort();
    let keywords =
        order_keywords_by_oracle_text(source.keywords.clone(), source.oracle_text.as_deref());
    let mut faces = if source.card_faces.is_empty() {
        vec![normalize_face(FaceInput {
            name: source.name.clone(),
            oracle_id: None,
            mana_cost: source.mana_cost,
            type_line: source.type_line,
            oracle_text: source.oracle_text,
            power: source.power,
            toughness: source.toughness,
            loyalty: source.loyalty,
            defense: source.defense,
            colors: source.colors,
            color_indicator: source.color_indicator,
            produced_mana: source.produced_mana.clone(),
        })?]
    } else {
        source
            .card_faces
            .into_iter()
            .map(|face| {
                normalize_face(FaceInput {
                    name: face.name,
                    oracle_id: face.oracle_id,
                    mana_cost: face.mana_cost,
                    type_line: face.type_line,
                    oracle_text: face.oracle_text,
                    power: face.power,
                    toughness: face.toughness,
                    loyalty: face.loyalty,
                    defense: face.defense,
                    colors: face.colors,
                    color_indicator: face.color_indicator,
                    produced_mana: face.produced_mana,
                })
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    if layout == Layout::Flip {
        crate::source_flip::share_characteristics(&mut faces);
    }
    let components = source
        .all_parts
        .into_iter()
        .map(normalize_component)
        .collect::<Result<Vec<_>, _>>()?;
    validate_color_symbols(source.color_identity.as_deref())?;
    validate_color_symbols(source.produced_mana.as_deref())?;
    let dungeon = if dungeon_geometry_from_ast && dungeon_geometry.is_none() {
        None
    } else {
        crate::source_dungeon::normalize(dungeon_geometry, &faces).map_err(|detail| {
            NormalizeError::new(NormalizeErrorKind::InvalidDungeonGeometry, detail)
        })?
    };
    Ok(NormalizedCard {
        oracle_id: source.oracle_id,
        local_id: source.local_id,
        name: source.name,
        original_set_codes,
        layout,
        faces,
        keywords,
        produced_mana: source.produced_mana,
        color_identity: source.color_identity,
        components,
        printing: PrintingFacts {
            source_schema_version: 1,
            printing_id: source.id,
            set_code: source.set,
            collector_number: source.collector_number,
            games: source.games,
            source_uri: source.scryfall_uri,
        },
        unconsumed_source_keys,
        deck_restrictions: attraction_lights(&source.attraction_light_sets),
        partner_with: None,
        casting_restrictions: BTreeSet::new(),
        dungeon,
    })
}

/// One restriction for each set of lit numbers. A number that no die shows is
/// dropped.
fn attraction_lights(sets: &[Vec<u8>]) -> BTreeSet<crate::CardDeckRestriction> {
    sets.iter()
        .map(|set| {
            let bits = set
                .iter()
                .filter(|number| (1..=6).contains(*number))
                .fold(0_u8, |bits, number| bits | (1 << number));
            crate::CardDeckRestriction::AttractionLights(bits)
        })
        .collect()
}

/// Order the source's keywords as the text prints them.
///
/// A keyword action (Scryfall's keyword-action catalog: Regenerate, Scry,
/// Treasure, ...) is printed inside an ability's sentence, never as a keyword
/// part of its own, so it takes no position: printed keywords keep their
/// order and unplaced actions follow them in source order. A keyword printed
/// with a mana cost permits ordering the standalone keywords, but retains
/// the source slots of costed abilities and actions: they are separate ability
/// sentences, not part of the rendered standalone keyword list. Landwalk is
/// Scryfall's umbrella for the printed landwalk (Islandwalk, Legendary
/// landwalk, ...) and is never printed itself: it keeps its source slot while
/// the printed keywords take their order around it. Any other unplaced keyword
/// leaves the source order unchanged.
pub(crate) fn order_keywords_by_oracle_text(
    keywords: Vec<String>,
    oracle_text: Option<&str>,
) -> Vec<String> {
    let Some(oracle_text) = oracle_text else {
        return keywords;
    };
    let mut positions = vec![None; keywords.len()];
    let mut costed = vec![false; keywords.len()];
    let mut position = 0;
    for part in oracle_text.lines().flat_map(|line| line.split([',', ';'])) {
        let keyword = part
            .split_once('(')
            .map_or(part, |(keyword, _)| keyword)
            .trim();
        let keyword_text = keyword.to_ascii_lowercase();
        let found = keywords.iter().enumerate().find_map(|(index, known)| {
            let known_text = known.to_ascii_lowercase();
            let suffix = keyword_text.strip_prefix(&known_text).unwrap_or_default();
            let mana_cost = (suffix.starts_with(' ') || suffix.starts_with('—'))
                && suffix.trim_start().trim_start_matches('—').starts_with('{');
            let bloodthirst_value = known_text == "bloodthirst" && {
                let value = suffix.trim();
                value.eq_ignore_ascii_case("x")
                    || (!value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
            };
            (keyword_text == known_text || mana_cost || bloodthirst_value)
                .then_some((index, mana_cost))
        });
        if let Some((index, is_costed)) = found.filter(|(index, _)| positions[*index].is_none()) {
            positions[index] = Some(position);
            costed[index] = is_costed;
            position += 1;
        }
    }
    if positions.iter().zip(&keywords).any(|(position, keyword)| {
        position.is_none() && !is_keyword_action(keyword) && keyword != "Landwalk"
    }) {
        return keywords;
    }
    if costed.iter().any(|costed| *costed) {
        let mut standalone = keywords
            .iter()
            .enumerate()
            .filter(|(index, _)| positions[*index].is_some() && !costed[*index])
            .collect::<Vec<_>>();
        standalone.sort_by_key(|(index, _)| positions[*index]);
        let mut ordered = keywords.clone();
        let mut printed = standalone.into_iter().map(|(_, keyword)| keyword);
        for (index, keyword) in ordered.iter_mut().enumerate() {
            if positions[index].is_some() && !costed[index] {
                keyword.clone_from(printed.next().expect("same standalone keyword count"));
            }
        }
        return ordered;
    }
    let umbrella = keywords
        .iter()
        .position(|keyword| keyword == "Landwalk")
        .filter(|index| positions[*index].is_none());
    let mut indexed = keywords.into_iter().enumerate().collect::<Vec<_>>();
    indexed.sort_by_key(|(index, _)| positions[*index].unwrap_or(usize::MAX));
    let mut ordered = indexed
        .into_iter()
        .map(|(_, keyword)| keyword)
        .collect::<Vec<_>>();
    if let Some(slot) = umbrella {
        let at = ordered
            .iter()
            .position(|keyword| keyword == "Landwalk")
            .expect("the umbrella stays listed");
        let landwalk = ordered.remove(at);
        ordered.insert(slot, landwalk);
    }
    ordered
}

/// Scryfall's keyword-action catalog (`/catalog/keyword-actions`), which the
/// source's keyword list mixes with keyword abilities.
pub(crate) fn is_keyword_action(keyword: &str) -> bool {
    const ACTIONS: &[&str] = &[
        "Abandon",
        "Activate",
        "Adapt",
        "Airbend",
        "Amass",
        "Assemble",
        "Assimilate",
        "Attach",
        "Behold",
        "Blight",
        "Bolster",
        "Cast",
        "Clash",
        "Cloak",
        "Collect evidence",
        "Conjure",
        "Connive",
        "Convert",
        "Counter",
        "Create",
        "Destroy",
        "Detain",
        "Discard",
        "Discover",
        "Double",
        "Draft from a spellbook",
        "Earthbend",
        "Endure",
        "Exchange",
        "Exert",
        "Exile",
        "Explore",
        "Face a dilemma",
        "Fateseal",
        "Fight",
        "Food",
        "Forage",
        "Goad",
        "Harness",
        "Heal",
        "Heist",
        "Incorporate",
        "Incubate",
        "Investigate",
        "Learn",
        "Manifest",
        "Manifest dread",
        "Meld",
        "Mill",
        "Monstrosity",
        "Open an Attraction",
        "Planeswalk",
        "Play",
        "Plot",
        "Populate",
        "Prepared",
        "Proliferate",
        "Recruit",
        "Regenerate",
        "Reveal",
        "Role token",
        "Roll to Visit Your Attractions",
        "Sacrifice",
        "Scry",
        "Seek",
        "Set in motion",
        "Shuffle",
        "Support",
        "Surveil",
        "Suspect",
        "Tap",
        "Time Travel",
        "Transform",
        "Treasure",
        "Triple",
        "Untap",
        "Venture into the dungeon",
        "Vote",
        "Waterbend",
    ];
    ACTIONS
        .iter()
        .any(|action| action.eq_ignore_ascii_case(keyword))
}

fn normalize_expansion_codes(values: &[String]) -> Result<Vec<ExpansionCode>, NormalizeError> {
    values
        .iter()
        .map(|value| {
            value.parse().map_err(|_| {
                NormalizeError::new(
                    NormalizeErrorKind::InvalidExpansionCode,
                    format!("original set code {value:?} is not canonical"),
                )
            })
        })
        .collect::<Result<BTreeSet<_>, _>>()
        .map(BTreeSet::into_iter)
        .map(Iterator::collect)
}

struct FaceInput {
    oracle_id: Option<String>,
    name: String,
    mana_cost: Option<String>,
    type_line: Option<String>,
    oracle_text: Option<String>,
    power: Option<String>,
    toughness: Option<String>,
    loyalty: Option<String>,
    defense: Option<String>,
    colors: Option<Vec<String>>,
    color_indicator: Option<Vec<String>>,
    produced_mana: Option<Vec<String>>,
}

fn normalize_face(input: FaceInput) -> Result<NormalizedFace, NormalizeError> {
    if input.name.is_empty() {
        return Err(NormalizeError::new(
            NormalizeErrorKind::MissingName,
            "face name is empty",
        ));
    }
    let type_line = input.type_line.ok_or_else(|| {
        NormalizeError::new(
            NormalizeErrorKind::MissingTypeLine,
            format!("face {:?} has no type line", input.name),
        )
    })?;
    if let Some(oracle_id) = &input.oracle_id
        && !is_uuid(oracle_id)
    {
        return Err(NormalizeError::new(
            NormalizeErrorKind::InvalidFaceOracleId,
            "face oracle_id must be a lowercase UUID",
        ));
    }
    validate_color_symbols(input.colors.as_deref())?;
    validate_color_symbols(input.color_indicator.as_deref())?;
    validate_color_symbols(input.produced_mana.as_deref())?;
    Ok(NormalizedFace {
        gift: None,
        oracle_id: input.oracle_id,
        name: input.name,
        mana_symbols: parse_mana_cost(input.mana_cost.as_deref().unwrap_or(""))?,
        kicker_additional_costs: Vec::new(),
        bestow_cost: None,
        evoke_cost: None,
        sneak_cost: None,
        evoke_exile_color: None,
        flashback_cost: None,
        flashback_additional_costs: Vec::new(),
        harmonize_cost: None,
        mayhem: None,
        freerunning_cost: None,
        freerunning_additional_costs: Vec::new(),
        prowl_cost: None,
        spectacle_cost: None,
        disturb_cost: None,
        converted_cast_cost: None,
        escape: None,
        suspend: None,
        madness_cost: None,
        miracle_cost: None,
        graveyard_discard_permission: None,
        buyback: None,
        mutate: None,
        splice: Vec::new(),
        type_line: parse_type_line(&type_line),
        oracle_text: input.oracle_text.unwrap_or_default(),
        power: input.power,
        toughness: input.toughness,
        loyalty: input.loyalty,
        defense: input.defense,
        colors: input.colors,
        color_indicator: input.color_indicator,
        produced_mana: input.produced_mana,
    })
}

fn normalize_component(source: CardComponentSource) -> Result<ComponentRelation, NormalizeError> {
    if !is_uuid(&source.id) {
        return Err(NormalizeError::new(
            NormalizeErrorKind::InvalidComponentId,
            "component id must be a lowercase UUID",
        ));
    }
    let kind = match source.component.as_str() {
        "combo_piece" => ComponentKind::ComboPiece,
        "meld_part" => ComponentKind::MeldPart,
        "meld_result" => ComponentKind::MeldResult,
        "token" => ComponentKind::Token,
        _ => {
            return Err(NormalizeError::new(
                NormalizeErrorKind::UnknownComponentKind,
                source.component,
            ));
        }
    };
    Ok(ComponentRelation {
        external_id: source.id,
        kind,
        name: source.name,
        type_line: source.type_line,
        source_uri: source.uri,
    })
}

fn validate_color_symbols(values: Option<&[String]>) -> Result<(), NormalizeError> {
    if let Some(invalid) = values
        .into_iter()
        .flatten()
        .find(|value| !matches!(value.as_str(), "W" | "U" | "B" | "R" | "G" | "C"))
    {
        return Err(NormalizeError::new(
            NormalizeErrorKind::InvalidColorSymbol,
            invalid,
        ));
    }
    Ok(())
}

pub(crate) fn parse_mana_cost(value: &str) -> Result<Vec<String>, NormalizeError> {
    let mut symbols = Vec::new();
    let mut rest = value;
    while !rest.is_empty() {
        let Some(open) = rest.strip_prefix('{') else {
            return Err(NormalizeError::new(
                NormalizeErrorKind::InvalidManaCost,
                value,
            ));
        };
        let Some((symbol, tail)) = open.split_once('}') else {
            return Err(NormalizeError::new(
                NormalizeErrorKind::InvalidManaCost,
                value,
            ));
        };
        if symbol.is_empty()
            || !symbol
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'/')
        {
            return Err(NormalizeError::new(
                NormalizeErrorKind::InvalidManaSymbol,
                symbol,
            ));
        }
        symbols.push(symbol.to_owned());
        rest = tail;
    }
    Ok(symbols)
}

fn parse_type_line(value: &str) -> TypeLine {
    let (left, right) = value.split_once(" — ").unwrap_or((value, ""));
    let (supertypes, card_types) = left
        .split_whitespace()
        .map(str::to_owned)
        .partition(|value| is_supertype(value));
    TypeLine {
        supertypes,
        card_types,
        subtypes: parse_subtypes(right),
    }
}

/// Each word is one subtype, except "Time Lord", the one creature type of two
/// words (rule 205.3m).
fn parse_subtypes(value: &str) -> Vec<String> {
    let mut subtypes: Vec<String> = Vec::new();
    for word in value.split_whitespace() {
        match subtypes.last_mut() {
            Some(last) if last == "Time" && word == "Lord" => last.push_str(" Lord"),
            Some(_) | None => subtypes.push(word.to_owned()),
        }
    }
    subtypes
}

fn is_supertype(value: &str) -> bool {
    matches!(value, "Basic" | "Legendary" | "Ongoing" | "Snow" | "World")
}

fn is_uuid(value: &str) -> bool {
    if value.len() != 36 {
        return false;
    }
    value.bytes().enumerate().all(|(index, byte)| match index {
        8 | 13 | 18 | 23 => byte == b'-',
        _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
    })
}

fn parse_layout(value: &str) -> Result<Layout, NormalizeError> {
    match value {
        "adventure" => Ok(Layout::Adventure),
        "art_series" => Ok(Layout::ArtSeries),
        "augment" => Ok(Layout::Augment),
        "case" => Ok(Layout::Case),
        "class" => Ok(Layout::Class),
        "double_faced_token" => Ok(Layout::DoubleFacedToken),
        "emblem" => Ok(Layout::Emblem),
        "flip" => Ok(Layout::Flip),
        "front_card" => Ok(Layout::FrontCard),
        "host" => Ok(Layout::Host),
        "leveler" => Ok(Layout::Leveler),
        "meld" => Ok(Layout::Meld),
        "modal_dfc" => Ok(Layout::ModalDfc),
        "mutate" => Ok(Layout::Mutate),
        "normal" => Ok(Layout::Normal),
        "planar" => Ok(Layout::Planar),
        "prepare" => Ok(Layout::Prepare),
        "prototype" => Ok(Layout::Prototype),
        "saga" => Ok(Layout::Saga),
        "scheme" => Ok(Layout::Scheme),
        "split" => Ok(Layout::Split),
        "token" => Ok(Layout::Token),
        "transform" => Ok(Layout::Transform),
        "vanguard" => Ok(Layout::Vanguard),
        _ => Err(NormalizeError::new(
            NormalizeErrorKind::UnknownLayout,
            format!("layout {value:?} is not classified"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{CardSource, NormalizeErrorKind, normalize};

    #[test]
    fn multiface_normalization_retains_absence_and_face_facts() {
        let source: CardSource = serde_json::from_str(
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000030","name":"Two Sides","layout":"transform","color_identity":[],"card_faces":[{"oracle_id":"00000000-0000-0000-0000-000000000031","name":"Front","type_line":"Creature — Human","colors":[],"power":"1","toughness":"1"},{"oracle_id":"00000000-0000-0000-0000-000000000032","name":"Back","type_line":"Creature — Wolf","colors":["G"],"color_indicator":["G"],"produced_mana":[]}]}"#,
        )
        .expect("source JSON");
        let normalized = normalize(source).expect("normalized card");

        assert_eq!(normalized.color_identity, Some(Vec::new()));
        assert_eq!(normalized.produced_mana, None);
        assert_eq!(normalized.faces[0].colors, Some(Vec::new()));
        assert_eq!(normalized.faces[0].produced_mana, None);
        assert_eq!(
            normalized.faces[1].color_indicator,
            Some(vec!["G".to_owned()])
        );
        assert_eq!(normalized.faces[1].produced_mana, Some(Vec::new()));
    }

    #[test]
    fn original_set_codes_are_validated_sorted_and_deduplicated() {
        let source: CardSource = serde_json::from_str(
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000030","name":"Provenance","original_set_codes":["ARN","ATQ","ARN"],"layout":"normal","type_line":"Artifact"}"#,
        )
        .expect("source JSON");
        let normalized = normalize(source).expect("normalized card");
        assert_eq!(
            normalized
                .original_set_codes
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["ARN", "ATQ"]
        );

        let invalid: CardSource = serde_json::from_str(
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000030","name":"Provenance","original_set_codes":["arn"],"layout":"normal","type_line":"Artifact"}"#,
        )
        .expect("source JSON");
        assert_eq!(
            normalize(invalid).expect_err("lowercase code").kind,
            NormalizeErrorKind::InvalidExpansionCode
        );
    }
}
