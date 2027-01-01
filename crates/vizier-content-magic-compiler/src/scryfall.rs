use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

use serde::{Deserialize, Deserializer, de};
use serde_json::Value;

use crate::CardSource;

const LEGACY_SOURCE_SCHEMA: u32 = 1;
const CANONICAL_COLLECTOR_SCHEMA: u32 = 2;
const SOURCE_SCHEMA_VERSION: u32 = 3;

const PRESENTATION_AND_PRINTING_FIELDS: &[&str] = &[
    "arena_id",
    "artist",
    "artist_ids",
    // Printings of one Attraction light up different numbers (CR 717.1), so
    // the lights belong to the printing, not the Oracle card.
    "attraction_lights",
    "booster",
    "border_color",
    "card_back_id",
    "cardmarket_id",
    "cmc",
    "content_warning",
    "digital",
    "edhrec_rank",
    "finishes",
    "flavor_name",
    "flavor_text",
    "foil",
    "frame",
    "frame_effects",
    "full_art",
    "game_changer",
    "game_changer_category",
    "highres_image",
    "illustration_id",
    "image_status",
    "image_updated_at",
    "image_uris",
    "legalities",
    "mtgo_foil_id",
    "mtgo_id",
    "multiverse_ids",
    "nonfoil",
    "oversized",
    "penny_rank",
    "preview",
    "prices",
    "prints_search_uri",
    "promo",
    "promo_types",
    "purchase_uris",
    "rarity",
    "related_uris",
    "released_at",
    "reprint",
    "reserved",
    "resource_id",
    "rulings_uri",
    "scryfall_set_uri",
    "security_stamp",
    "set_id",
    "set_name",
    "set_search_uri",
    "set_type",
    "set_uri",
    "story_spotlight",
    "tcgplayer_etched_id",
    "tcgplayer_id",
    "textless",
    "uri",
    "variation",
    "variation_of",
    "watermark",
];

const FACE_PRESENTATION_FIELDS: &[&str] = &[
    "artist",
    "artist_id",
    "flavor_name",
    "flavor_text",
    "illustration_id",
    "image_uris",
    "printed_name",
    "printed_text",
    "printed_type_line",
    "watermark",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetInventory {
    pub schema_version: u32,
    pub set_code: String,
    pub oracle_release: String,
    pub oracle_sha256: String,
    pub membership_sha256: String,
    pub printing_count: u32,
    pub oracle_card_count: u32,
    pub cards: Vec<SetInventoryCard>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetInventoryCard {
    pub name: String,
    pub oracle_id: String,
    pub collector_numbers: Vec<String>,
    pub original_set_codes: Vec<String>,
    /// For an Attraction, each set of lit numbers that a printing shows.
    pub attraction_light_sets: Vec<Vec<u8>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSetInventory {
    schema_version: u32,
    set_code: String,
    oracle_release: String,
    oracle_sha256: String,
    membership_sha256: String,
    printing_count: u32,
    oracle_card_count: u32,
    cards: Vec<RawSetInventoryCard>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSetInventoryCard {
    name: String,
    oracle_id: String,
    collector_numbers: Vec<RawCollectorNumber>,
    #[serde(default)]
    original_set_codes: Vec<String>,
    #[serde(default)]
    attraction_light_sets: Vec<Vec<u8>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawCollectorNumber {
    Legacy(u32),
    Canonical(String),
}

impl<'de> Deserialize<'de> for SetInventory {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawSetInventory::deserialize(deserializer)?;
        let cards = raw
            .cards
            .into_iter()
            .map(|card| convert_inventory_card(raw.schema_version, card))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            schema_version: raw.schema_version,
            set_code: raw.set_code,
            oracle_release: raw.oracle_release,
            oracle_sha256: raw.oracle_sha256,
            membership_sha256: raw.membership_sha256,
            printing_count: raw.printing_count,
            oracle_card_count: raw.oracle_card_count,
            cards,
        })
    }
}

fn convert_inventory_card<E>(
    schema_version: u32,
    raw: RawSetInventoryCard,
) -> Result<SetInventoryCard, E>
where
    E: de::Error,
{
    let collector_numbers =
        raw.collector_numbers
            .into_iter()
            .map(|collector| match (schema_version, collector) {
                (
                    LEGACY_SOURCE_SCHEMA | SOURCE_SCHEMA_VERSION,
                    RawCollectorNumber::Legacy(value),
                ) if value > 0 => Ok(value.to_string()),
                (
                    CANONICAL_COLLECTOR_SCHEMA | SOURCE_SCHEMA_VERSION,
                    RawCollectorNumber::Canonical(value),
                ) => Ok(value),
                (LEGACY_SOURCE_SCHEMA, RawCollectorNumber::Legacy(_)) => Err(E::custom(
                    "schema-1 collector numbers must be positive integers",
                )),
                (LEGACY_SOURCE_SCHEMA, RawCollectorNumber::Canonical(_)) => {
                    Err(E::custom("schema-1 collector numbers must be integers"))
                }
                (CANONICAL_COLLECTOR_SCHEMA, RawCollectorNumber::Legacy(_)) => {
                    Err(E::custom("schema-2 collector numbers must be strings"))
                }
                (SOURCE_SCHEMA_VERSION, RawCollectorNumber::Legacy(_)) => Err(E::custom(
                    "schema-3 integer collector numbers must be positive",
                )),
                (_, _) => Err(E::custom("unsupported set inventory schema version")),
            })
            .collect::<Result<Vec<_>, _>>()?;
    Ok(SetInventoryCard {
        name: raw.name,
        oracle_id: raw.oracle_id,
        collector_numbers,
        original_set_codes: raw.original_set_codes,
        attraction_light_sets: raw.attraction_light_sets,
    })
}

#[derive(Deserialize)]
struct ScryfallIdentity {
    oracle_id: String,
}

#[derive(Debug)]
pub enum ScryfallAdapterError {
    Json(serde_json::Error),
    InvalidTag {
        path: String,
        expected: &'static str,
    },
    UnknownFields(Vec<String>),
}

impl fmt::Display for ScryfallAdapterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(formatter, "invalid Scryfall JSON: {error}"),
            Self::InvalidTag { path, expected } => {
                write!(formatter, "Scryfall field {path} must equal {expected:?}")
            }
            Self::UnknownFields(fields) => {
                write!(
                    formatter,
                    "unclassified Scryfall fields: {}",
                    fields.join(", ")
                )
            }
        }
    }
}

impl Error for ScryfallAdapterError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            Self::InvalidTag { .. } | Self::UnknownFields(_) => None,
        }
    }
}

#[derive(Debug)]
pub enum ScryfallSetImportError {
    InventoryJson(serde_json::Error),
    InvalidInventory(&'static str),
    Source {
        line: usize,
        source: ScryfallAdapterError,
    },
    DuplicateOracleId(String),
    NameMismatch {
        expected: String,
        actual: String,
    },
    MissingOracleIds(Vec<String>),
}

impl fmt::Display for ScryfallSetImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InventoryJson(error) => write!(formatter, "invalid set inventory JSON: {error}"),
            Self::InvalidInventory(reason) => write!(formatter, "invalid set inventory: {reason}"),
            Self::Source { line, source } => write!(formatter, "source line {line}: {source}"),
            Self::DuplicateOracleId(oracle_id) => {
                write!(formatter, "Oracle bulk repeats selected ID {oracle_id}")
            }
            Self::NameMismatch { expected, actual } => write!(
                formatter,
                "inventory name {expected:?} does not match Oracle name {actual:?}"
            ),
            Self::MissingOracleIds(oracle_ids) => {
                write!(
                    formatter,
                    "Oracle bulk lacks IDs: {}",
                    oracle_ids.join(", ")
                )
            }
        }
    }
}

impl Error for ScryfallSetImportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InventoryJson(error) => Some(error),
            Self::Source { source, .. } => Some(source),
            Self::InvalidInventory(_)
            | Self::DuplicateOracleId(_)
            | Self::NameMismatch { .. }
            | Self::MissingOracleIds(_) => None,
        }
    }
}

/// Decodes one raw Scryfall card object into the canonical source record.
///
/// # Errors
///
/// Returns a typed error for malformed JSON, an invalid Scryfall discriminator,
/// a non-English record, or a source field that the adapter has not classified.
pub fn decode_scryfall_json_line(input: &str) -> Result<CardSource, ScryfallAdapterError> {
    let mut source: CardSource = serde_json::from_str(input).map_err(ScryfallAdapterError::Json)?;
    validate_scryfall_source(&mut source)?;
    Ok(source)
}

/// Selects a set from one raw Scryfall Oracle JSONL stream.
///
/// # Errors
///
/// Returns a typed failure for an invalid inventory, malformed source record,
/// duplicate or missing Oracle identity, name mismatch, or unclassified field.
pub fn import_scryfall_set_json_lines(
    oracle_json_lines: &str,
    inventory_json: &str,
) -> Result<Vec<CardSource>, ScryfallSetImportError> {
    let mut sets = import_scryfall_sets_json_lines(oracle_json_lines, &[inventory_json])?;
    Ok(sets.remove(0))
}

/// Selects several sets with one scan of the raw Scryfall Oracle JSONL stream.
///
/// Results follow inventory order and each inventory's card order. Shared Oracle
/// records are decoded once, then receive each set's pinned printing facts.
///
/// # Errors
///
/// Enforces the same source and inventory checks as the single-set importer.
/// An empty inventory list is invalid; a failure in any set rejects the batch.
pub fn import_scryfall_sets_json_lines(
    oracle_json_lines: &str,
    inventory_json: &[&str],
) -> Result<Vec<Vec<CardSource>>, ScryfallSetImportError> {
    if inventory_json.is_empty() {
        return Err(ScryfallSetImportError::InvalidInventory(
            "at least one set is required",
        ));
    }
    let inventories = inventory_json
        .iter()
        .map(|json| {
            let inventory =
                serde_json::from_str(json).map_err(ScryfallSetImportError::InventoryJson)?;
            validate_inventory(&inventory)?;
            Ok(inventory)
        })
        .collect::<Result<Vec<SetInventory>, ScryfallSetImportError>>()?;
    let mut wanted: BTreeMap<&str, Vec<&SetInventoryCard>> = BTreeMap::new();
    for inventory in &inventories {
        for card in &inventory.cards {
            wanted.entry(&card.oracle_id).or_default().push(card);
        }
    }
    let found = select_oracle_sources(oracle_json_lines, &wanted)?;
    inventories
        .iter()
        .map(|inventory| prepare_inventory_sources(inventory, &found))
        .collect()
}

fn select_oracle_sources(
    oracle_json_lines: &str,
    wanted: &BTreeMap<&str, Vec<&SetInventoryCard>>,
) -> Result<BTreeMap<String, CardSource>, ScryfallSetImportError> {
    let mut found = BTreeMap::new();
    for (index, line) in oracle_json_lines.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let identity: ScryfallIdentity =
            serde_json::from_str(line).map_err(|error| ScryfallSetImportError::Source {
                line: index + 1,
                source: ScryfallAdapterError::Json(error),
            })?;
        let Some(cards) = wanted.get(identity.oracle_id.as_str()) else {
            continue;
        };
        let source =
            decode_scryfall_json_line(line).map_err(|source| ScryfallSetImportError::Source {
                line: index + 1,
                source,
            })?;
        for card in cards {
            if source.name != card.name {
                return Err(ScryfallSetImportError::NameMismatch {
                    expected: card.name.clone(),
                    actual: source.name,
                });
            }
        }
        if found.insert(source.oracle_id.clone(), source).is_some() {
            return Err(ScryfallSetImportError::DuplicateOracleId(
                identity.oracle_id,
            ));
        }
    }
    Ok(found)
}

fn prepare_inventory_sources(
    inventory: &SetInventory,
    found: &BTreeMap<String, CardSource>,
) -> Result<Vec<CardSource>, ScryfallSetImportError> {
    let missing = inventory
        .cards
        .iter()
        .filter(|card| !found.contains_key(&card.oracle_id))
        .map(|card| card.oracle_id.clone())
        .collect::<BTreeSet<_>>();
    if !missing.is_empty() {
        return Err(ScryfallSetImportError::MissingOracleIds(
            missing.into_iter().collect(),
        ));
    }
    Ok(inventory
        .cards
        .iter()
        .map(|card| {
            let mut source = found[&card.oracle_id].clone();
            prepare_set_source(&mut source, &inventory.set_code, card);
            source
        })
        .collect())
}

fn validate_scryfall_source(source: &mut CardSource) -> Result<(), ScryfallAdapterError> {
    require_tag(&mut source.audit_sidecar, "object", "card", "object")?;
    require_tag(&mut source.audit_sidecar, "lang", "en", "lang")?;
    remove_fields(&mut source.audit_sidecar, PRESENTATION_AND_PRINTING_FIELDS);
    let mut unknown = source.audit_sidecar.keys().cloned().collect::<Vec<_>>();
    for (index, face) in source.card_faces.iter_mut().enumerate() {
        optional_tag(
            &mut face.audit_sidecar,
            "object",
            "card_face",
            &format!("card_faces[{index}].object"),
        )?;
        remove_fields(&mut face.audit_sidecar, FACE_PRESENTATION_FIELDS);
        unknown.extend(
            face.audit_sidecar
                .keys()
                .map(|key| format!("card_faces[{index}].{key}")),
        );
    }
    for (index, part) in source.all_parts.iter_mut().enumerate() {
        require_tag(
            &mut part.audit_sidecar,
            "object",
            "related_card",
            &format!("all_parts[{index}].object"),
        )?;
        unknown.extend(
            part.audit_sidecar
                .keys()
                .map(|key| format!("all_parts[{index}].{key}")),
        );
    }
    unknown.sort();
    if unknown.is_empty() {
        Ok(())
    } else {
        Err(ScryfallAdapterError::UnknownFields(unknown))
    }
}

fn validate_inventory(inventory: &SetInventory) -> Result<(), ScryfallSetImportError> {
    if inventory.schema_version != LEGACY_SOURCE_SCHEMA
        && inventory.schema_version != CANONICAL_COLLECTOR_SCHEMA
        && inventory.schema_version != SOURCE_SCHEMA_VERSION
    {
        return Err(ScryfallSetImportError::InvalidInventory(
            "unsupported schema version",
        ));
    }
    if !(3..=5).contains(&inventory.set_code.len())
        || !inventory
            .set_code
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
    {
        return Err(ScryfallSetImportError::InvalidInventory("invalid set code"));
    }
    let expected_cards = usize::try_from(inventory.oracle_card_count)
        .map_err(|_| ScryfallSetImportError::InvalidInventory("card count does not fit usize"))?;
    if inventory.cards.len() != expected_cards {
        return Err(ScryfallSetImportError::InvalidInventory(
            "Oracle card count does not match entries",
        ));
    }
    validate_inventory_cards(inventory)
}

fn validate_inventory_cards(inventory: &SetInventory) -> Result<(), ScryfallSetImportError> {
    let mut oracle_ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut collectors = BTreeSet::new();
    for card in &inventory.cards {
        if card.name.is_empty() || card.collector_numbers.is_empty() {
            return Err(ScryfallSetImportError::InvalidInventory(
                "card identity or collector numbers are empty",
            ));
        }
        if !oracle_ids.insert(&card.oracle_id) || !names.insert(&card.name) {
            return Err(ScryfallSetImportError::InvalidInventory(
                "duplicate Oracle identity or name",
            ));
        }
        for collector in &card.collector_numbers {
            if !valid_collector_number(collector) || !collectors.insert(collector) {
                return Err(ScryfallSetImportError::InvalidInventory(
                    "invalid or duplicate collector number",
                ));
            }
        }
        let provenance_is_valid = !card.original_set_codes.is_empty()
            && card
                .original_set_codes
                .windows(2)
                .all(|pair| pair[0] < pair[1])
            && card
                .original_set_codes
                .iter()
                .all(|code| valid_set_code(code));
        if inventory.schema_version == SOURCE_SCHEMA_VERSION {
            if !provenance_is_valid {
                return Err(ScryfallSetImportError::InvalidInventory(
                    "original set provenance is not canonical",
                ));
            }
        } else if !card.original_set_codes.is_empty() {
            return Err(ScryfallSetImportError::InvalidInventory(
                "legacy inventory contains original set provenance",
            ));
        }
    }
    let expected_printings = usize::try_from(inventory.printing_count).map_err(|_| {
        ScryfallSetImportError::InvalidInventory("printing count does not fit usize")
    })?;
    if collectors.len() != expected_printings {
        return Err(ScryfallSetImportError::InvalidInventory(
            "printing count does not match collector numbers",
        ));
    }
    if inventory.oracle_release.is_empty()
        || inventory.oracle_sha256.len() != 64
        || inventory.membership_sha256.len() != 64
    {
        return Err(ScryfallSetImportError::InvalidInventory(
            "release identity or source hash is invalid",
        ));
    }
    Ok(())
}

/// Scryfall collector numbers are opaque printing identifiers: besides plain
/// and suffixed numbers they include letter prefixes such as starter-deck `S7`
/// and digit-free Secret Lair identifiers such as `VS`.
fn valid_collector_number(value: &str) -> bool {
    !value.is_empty()
        && value.trim() == value
        && !value
            .chars()
            .any(|character| character.is_control() || character == '|')
}

fn valid_set_code(value: &str) -> bool {
    (3..=8).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

fn prepare_set_source(source: &mut CardSource, set_code: &str, card: &SetInventoryCard) {
    source.id = None;
    source.set = Some(set_code.to_owned());
    source
        .original_set_codes
        .clone_from(&card.original_set_codes);
    source.collector_number = card.collector_numbers.first().cloned();
    source
        .attraction_light_sets
        .clone_from(&card.attraction_light_sets);
    source.games = vec!["paper".to_owned()];
    source.scryfall_uri = None;
}

fn remove_fields(values: &mut BTreeMap<String, Value>, fields: &[&str]) {
    for field in fields {
        values.remove(*field);
    }
}

fn require_tag(
    values: &mut BTreeMap<String, Value>,
    field: &str,
    expected: &'static str,
    path: &str,
) -> Result<(), ScryfallAdapterError> {
    let matches = values
        .remove(field)
        .is_some_and(|value| value.as_str() == Some(expected));
    if matches {
        Ok(())
    } else {
        Err(ScryfallAdapterError::InvalidTag {
            path: path.to_owned(),
            expected,
        })
    }
}

fn optional_tag(
    values: &mut BTreeMap<String, Value>,
    field: &str,
    expected: &'static str,
    path: &str,
) -> Result<(), ScryfallAdapterError> {
    if !values.contains_key(field) {
        return Ok(());
    }
    require_tag(values, field, expected, path)
}
