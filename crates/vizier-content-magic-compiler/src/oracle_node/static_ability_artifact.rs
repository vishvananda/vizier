//! Registry names for artifact subtypes.
#![forbid(clippy::wildcard_enum_match_arm)]

/// The registry name of an artifact subtype. None of them gives its
/// object an ability (rule 205.3g), so a replacement is the name alone.
pub(super) fn artifact_name(
    kind: &oracle_ir_grammar::model::mtg_types::ArtifactType,
) -> &'static str {
    use oracle_ir_grammar::model::mtg_types::ArtifactType;
    match kind {
        ArtifactType::Attraction => "Attraction",
        ArtifactType::Blood => "Blood",
        ArtifactType::Bobblehead => "Bobblehead",
        ArtifactType::Book => "Book",
        ArtifactType::Clue => "Clue",
        ArtifactType::Equipment => "Equipment",
        ArtifactType::Food => "Food",
        ArtifactType::Fortification => "Fortification",
        ArtifactType::Gold => "Gold",
        ArtifactType::Heartwood => "Heartwood",
        ArtifactType::Incubator => "Incubator",
        ArtifactType::Infinity => "Infinity",
        ArtifactType::Junk => "Junk",
        ArtifactType::Lander => "Lander",
        ArtifactType::Map => "Map",
        ArtifactType::Mutagen => "Mutagen",
        ArtifactType::Powerstone => "Powerstone",
        ArtifactType::Spacecraft => "Spacecraft",
        ArtifactType::Stone => "Stone",
        ArtifactType::Treasure => "Treasure",
        ArtifactType::Vehicle => "Vehicle",
        ArtifactType::Vibranium => "Vibranium",
        ArtifactType::Communicator => "Communicator",
        ArtifactType::Nail => "Nail",
        ArtifactType::Note => "Note",
    }
}
