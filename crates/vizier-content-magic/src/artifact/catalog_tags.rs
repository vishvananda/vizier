pub(super) use super::super::program_tags::unknown;
use super::{
    AbilityKind, AbilityTrait, AbilityZone, ArtifactError, ComponentKind, ManaKind,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerStep,
};

pub(super) const fn activation_authority_tag(authority: crate::ActivationAuthority) -> u8 {
    authority.tag()
}

pub(super) fn decode_activation_authority(
    tag: u8,
) -> Result<crate::ActivationAuthority, ArtifactError> {
    crate::ActivationAuthority::from_tag(tag).ok_or_else(|| unknown("activation authority", tag))
}

pub(super) const fn counter_kind_tag(counter: crate::CounterKind) -> u8 {
    counter.tag()
}

pub(super) fn decode_counter_kind(tag: u8) -> Result<crate::CounterKind, ArtifactError> {
    crate::CounterKind::from_runtime_tag(i64::from(tag)).ok_or_else(|| unknown("counter kind", tag))
}

pub(super) const fn ability_kind_tag(value: AbilityKind) -> u8 {
    match value {
        AbilityKind::Spell => 1,
        AbilityKind::Activated => 2,
        AbilityKind::Triggered => 3,
        AbilityKind::Static => 4,
    }
}

pub(super) fn decode_ability_kind(tag: u8) -> Result<AbilityKind, ArtifactError> {
    Ok(match tag {
        1 => AbilityKind::Spell,
        2 => AbilityKind::Activated,
        3 => AbilityKind::Triggered,
        4 => AbilityKind::Static,
        _ => return Err(unknown("ability_kind", tag)),
    })
}

pub(super) const fn ability_zone_tag(value: AbilityZone) -> u8 {
    match value {
        AbilityZone::Any => 1,
        AbilityZone::Library => 2,
        AbilityZone::Hand => 3,
        AbilityZone::Battlefield => 4,
        AbilityZone::Graveyard => 5,
        AbilityZone::Stack => 6,
        AbilityZone::Exile => 7,
        AbilityZone::Command => 8,
        AbilityZone::Ante => 9,
        AbilityZone::Sideboard => 10,
    }
}

pub(super) fn decode_ability_zone(tag: u8) -> Result<AbilityZone, ArtifactError> {
    Ok(match tag {
        1 => AbilityZone::Any,
        2 => AbilityZone::Library,
        3 => AbilityZone::Hand,
        4 => AbilityZone::Battlefield,
        5 => AbilityZone::Graveyard,
        6 => AbilityZone::Stack,
        7 => AbilityZone::Exile,
        8 => AbilityZone::Command,
        9 => AbilityZone::Ante,
        10 => AbilityZone::Sideboard,
        _ => return Err(unknown("ability_zone", tag)),
    })
}

#[test]
fn ninjutsu_zone_tags_round_trip_and_unknown_tags_are_refused() {
    let zones = [AbilityZone::Hand, AbilityZone::Command];
    let tags: Vec<_> = zones.into_iter().map(ability_zone_tag).collect();
    assert_eq!(tags, [3, 8]);
    let round_trip: Vec<_> = tags
        .into_iter()
        .map(|tag| decode_ability_zone(tag).unwrap())
        .collect();
    assert_eq!(round_trip, zones);
    let predicate = crate::ZonePredicate {
        zones: zones.into(),
    };
    let mut encoder = super::Encoder::default();
    super::encode_zones(&mut encoder, &predicate).unwrap();
    let bytes = encoder.finish();
    let mut decoder = super::Decoder::new(&bytes).unwrap();
    assert_eq!(super::decode_zones(&mut decoder).unwrap(), predicate);
    decoder.finish().unwrap();
    let mut invalid = bytes;
    *invalid.last_mut().unwrap() = u8::MAX;
    assert!(super::decode_zones(&mut super::Decoder::new(&invalid).unwrap()).is_err());
    assert!(decode_ability_zone(0).is_err());
    assert!(decode_ability_zone(11).is_err());
    assert!(decode_ability_zone(u8::MAX).is_err());
}

pub(super) const fn ability_trait_tag(value: AbilityTrait) -> u8 {
    match value {
        AbilityTrait::ManaAbility => 1,
        AbilityTrait::LoyaltyAbility => 2,
        AbilityTrait::CharacteristicDefining => 3,
        AbilityTrait::SpellAbility => 4,
        AbilityTrait::TriggeredAbility => 5,
        AbilityTrait::StaticAbility => 6,
        AbilityTrait::AuraSpell => 7,
        AbilityTrait::UsesAttachedObject => 8,
        AbilityTrait::TargetsEqualChosenX => 9,
        AbilityTrait::Rampage => 10,
        AbilityTrait::AttachesTargetToTarget => 11,
        AbilityTrait::CardNameSelfReference => 12,
        AbilityTrait::ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount => 13,
        AbilityTrait::DistributesChosenXAmongTargets => 14,
        AbilityTrait::DistributesCountAmongTargets => 26,
        AbilityTrait::DistributesUpToCountAmongTargets => 33,
        AbilityTrait::ModesTargetDifferentPlayers => 27,
        AbilityTrait::OptionalResolution => 15,
        AbilityTrait::XNotZero => 28,
        AbilityTrait::ResolvesWithIllegalTargets => 53,
        AbilityTrait::ChosenCostObjects(relation) => match relation {
            crate::CostObjectRelation::ShareName => 29,
            crate::CostObjectRelation::ShareColor => 30,
            crate::CostObjectRelation::ShareCreatureType => 31,
            crate::CostObjectRelation::DifferentNames => 32,
        },
        AbilityTrait::ChooseModesOnResolution => 22,
        AbilityTrait::ClassLevel(_) => 17,
        AbilityTrait::Solved => 21,
        AbilityTrait::LevelRange { .. } => 19,
        AbilityTrait::Equip => 16,
        AbilityTrait::Reconfigure => 20,
        AbilityTrait::ShortCardNameSelfReference => 18,
        AbilityTrait::TriggerOnceEachTurn => 23,
        AbilityTrait::TriggerOnlyOnce => 24,
        AbilityTrait::TriggerTimesEachTurn(_) => 25,
    }
}

pub(super) fn decode_ability_trait(tag: u8) -> Result<AbilityTrait, ArtifactError> {
    Ok(match tag {
        1 => AbilityTrait::ManaAbility,
        2 => AbilityTrait::LoyaltyAbility,
        3 => AbilityTrait::CharacteristicDefining,
        4 => AbilityTrait::SpellAbility,
        5 => AbilityTrait::TriggeredAbility,
        6 => AbilityTrait::StaticAbility,
        7 => AbilityTrait::AuraSpell,
        8 => AbilityTrait::UsesAttachedObject,
        9 => AbilityTrait::TargetsEqualChosenX,
        10 => AbilityTrait::Rampage,
        11 => AbilityTrait::AttachesTargetToTarget,
        12 => AbilityTrait::CardNameSelfReference,
        13 => AbilityTrait::ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount,
        14 => AbilityTrait::DistributesChosenXAmongTargets,
        26 => AbilityTrait::DistributesCountAmongTargets,
        33 => AbilityTrait::DistributesUpToCountAmongTargets,
        27 => AbilityTrait::ModesTargetDifferentPlayers,
        15 => AbilityTrait::OptionalResolution,
        28 => AbilityTrait::XNotZero,
        53 => AbilityTrait::ResolvesWithIllegalTargets,
        29 => AbilityTrait::ChosenCostObjects(crate::CostObjectRelation::ShareName),
        30 => AbilityTrait::ChosenCostObjects(crate::CostObjectRelation::ShareColor),
        31 => AbilityTrait::ChosenCostObjects(crate::CostObjectRelation::ShareCreatureType),
        32 => AbilityTrait::ChosenCostObjects(crate::CostObjectRelation::DifferentNames),
        22 => AbilityTrait::ChooseModesOnResolution,
        23 => AbilityTrait::TriggerOnceEachTurn,
        24 => AbilityTrait::TriggerOnlyOnce,
        25 => AbilityTrait::TriggerTimesEachTurn(0),
        17 => AbilityTrait::ClassLevel(0),
        21 => AbilityTrait::Solved,
        16 => AbilityTrait::Equip,
        20 => AbilityTrait::Reconfigure,
        18 => AbilityTrait::ShortCardNameSelfReference,
        19 => AbilityTrait::LevelRange {
            minimum: 0,
            maximum: None,
        },
        _ => return Err(unknown("ability_trait", tag)),
    })
}

pub(super) const fn trigger_event_tag(value: TriggerEventKind) -> u8 {
    match value {
        TriggerEventKind::LastCounterRemoved(_) => 28,
        TriggerEventKind::CountersPlaced(_) => 41,
        TriggerEventKind::CounterPlaced(_) => 42,
        TriggerEventKind::CounterRemoved(_) => 60,
        TriggerEventKind::CountersRemoved(_) => 61,
        TriggerEventKind::AnyCountersPlaced => 63,
        TriggerEventKind::AnyCountersRemoved => 64,
        TriggerEventKind::Reflexive => 33,
        TriggerEventKind::ZoneChange => 1,
        TriggerEventKind::SpellCast => 2,
        TriggerEventKind::AbilityActivated => 3,
        TriggerEventKind::Damage => 4,
        TriggerEventKind::StepOrPhase => 5,
        TriggerEventKind::StateTrigger => 6,
        TriggerEventKind::CombatBlock => 7,
        TriggerEventKind::PermanentTapped => 8,
        TriggerEventKind::LandPlayed => 9,
        TriggerEventKind::AttackersDeclared => 10,
        TriggerEventKind::AttackerUnblocked => 11,
        TriggerEventKind::BecomesBlocking => 12,
        TriggerEventKind::BecomesBlocked => 13,
        TriggerEventKind::BecomesUntapped => 14,
        TriggerEventKind::ControllerChanged => 15,
        TriggerEventKind::LifeChange => 16,
        TriggerEventKind::BecomesTarget => 17,
        TriggerEventKind::BecomesPlotted => 18,
        TriggerEventKind::ClassLevel(_) => 19,
        TriggerEventKind::SagaChapter(_) => 25,
        TriggerEventKind::FinalChapterTriggered => 72,
        TriggerEventKind::EvidenceCollected => 27,
        TriggerEventKind::MiracleRevealed => 29,
        TriggerEventKind::FinishVoting => 73,
        TriggerEventKind::DayNightChanged => 32,
        TriggerEventKind::RoomFullyUnlocked => 30,
        TriggerEventKind::RoomDoorUnlocked => 34,
        TriggerEventKind::TurnsFaceUp => 35,
        TriggerEventKind::Transforms => 38,
        TriggerEventKind::PhasesIn => 39,
        TriggerEventKind::PhasesOut => 40,
        TriggerEventKind::Mutates => 59,
        TriggerEventKind::Specializes => 70,
        TriggerEventKind::AttractionVisited => 71,
        TriggerEventKind::BecomesMonstrous => 36,
        TriggerEventKind::DrawCard => 20,
        TriggerEventKind::EnlistedAsAttacker => 31,
        TriggerEventKind::ExertedAsAttacker => 21,
        TriggerEventKind::CreatureBlocks => 22,
        TriggerEventKind::SpellCopied => 23,
        TriggerEventKind::LifeGain => 24,
        TriggerEventKind::DungeonRoomEntered(_) => 26,
        TriggerEventKind::PlayerAction(_) => 37,
        TriggerEventKind::ObjectAct(_) => 62,
    }
}

pub(super) fn decode_trigger_event(tag: u8) -> Result<TriggerEventKind, ArtifactError> {
    Ok(match tag {
        28 => TriggerEventKind::LastCounterRemoved(crate::CounterKind::Time),
        41 => TriggerEventKind::CountersPlaced(crate::CounterKind::Time),
        42 => TriggerEventKind::CounterPlaced(crate::CounterKind::Time),
        60 => TriggerEventKind::CounterRemoved(crate::CounterKind::Time),
        61 => TriggerEventKind::CountersRemoved(crate::CounterKind::Time),
        63 => TriggerEventKind::AnyCountersPlaced,
        64 => TriggerEventKind::AnyCountersRemoved,
        1 => TriggerEventKind::ZoneChange,
        2 => TriggerEventKind::SpellCast,
        3 => TriggerEventKind::AbilityActivated,
        4 => TriggerEventKind::Damage,
        5 => TriggerEventKind::StepOrPhase,
        6 => TriggerEventKind::StateTrigger,
        7 => TriggerEventKind::CombatBlock,
        8 => TriggerEventKind::PermanentTapped,
        9 => TriggerEventKind::LandPlayed,
        10 => TriggerEventKind::AttackersDeclared,
        11 => TriggerEventKind::AttackerUnblocked,
        12 => TriggerEventKind::BecomesBlocking,
        13 => TriggerEventKind::BecomesBlocked,
        14 => TriggerEventKind::BecomesUntapped,
        15 => TriggerEventKind::ControllerChanged,
        16 => TriggerEventKind::LifeChange,
        17 => TriggerEventKind::BecomesTarget,
        18 => TriggerEventKind::BecomesPlotted,
        19 => TriggerEventKind::ClassLevel(0),
        25 => TriggerEventKind::SagaChapter(0),
        72 => TriggerEventKind::FinalChapterTriggered,
        33 => TriggerEventKind::Reflexive,
        27 => TriggerEventKind::EvidenceCollected,
        29 => TriggerEventKind::MiracleRevealed,
        30 => TriggerEventKind::RoomFullyUnlocked,
        34 => TriggerEventKind::RoomDoorUnlocked,
        35 => TriggerEventKind::TurnsFaceUp,
        38 => TriggerEventKind::Transforms,
        39 => TriggerEventKind::PhasesIn,
        40 => TriggerEventKind::PhasesOut,
        59 => TriggerEventKind::Mutates,
        70 => TriggerEventKind::Specializes,
        71 => TriggerEventKind::AttractionVisited,
        36 => TriggerEventKind::BecomesMonstrous,
        73 => TriggerEventKind::FinishVoting,
        32 => TriggerEventKind::DayNightChanged,
        20 => TriggerEventKind::DrawCard,
        31 => TriggerEventKind::EnlistedAsAttacker,
        21 => TriggerEventKind::ExertedAsAttacker,
        22 => TriggerEventKind::CreatureBlocks,
        23 => TriggerEventKind::SpellCopied,
        24 => TriggerEventKind::LifeGain,
        26 => TriggerEventKind::DungeonRoomEntered(crate::dungeon::DungeonRoomId(0)),
        // The payload follows the tag; this is a placeholder.
        37 => TriggerEventKind::PlayerAction(crate::PlayerAction::Scry),
        62 => TriggerEventKind::ObjectAct(crate::ObjectAct::Crews),
        _ => return Err(unknown("trigger_event", tag)),
    })
}

pub(super) const fn trigger_step_tag(value: TriggerStep) -> u8 {
    value.tag()
}

pub(super) fn decode_trigger_step(tag: u8) -> Result<TriggerStep, ArtifactError> {
    TriggerStep::from_tag(tag).ok_or_else(|| unknown("trigger_step", tag))
}

pub(super) const fn source_tap_condition_tag(value: SourceTapCondition) -> u8 {
    match value {
        SourceTapCondition::Any => 1,
        SourceTapCondition::Tapped => 2,
        SourceTapCondition::Untapped => 3,
    }
}

pub(super) fn decode_source_tap_condition(tag: u8) -> Result<SourceTapCondition, ArtifactError> {
    Ok(match tag {
        1 => SourceTapCondition::Any,
        2 => SourceTapCondition::Tapped,
        3 => SourceTapCondition::Untapped,
        _ => return Err(unknown("source_tap_condition", tag)),
    })
}

pub(super) const fn trigger_controller_scope_tag(value: TriggerControllerScope) -> u8 {
    match value {
        TriggerControllerScope::Any => 1,
        TriggerControllerScope::SourceController => 2,
        TriggerControllerScope::AttachedController => 3,
        TriggerControllerScope::OpponentOfSourceController => 4,
        TriggerControllerScope::ChosenPlayer => 5,
    }
}

pub(super) fn decode_trigger_controller_scope(
    tag: u8,
) -> Result<TriggerControllerScope, ArtifactError> {
    Ok(match tag {
        1 => TriggerControllerScope::Any,
        2 => TriggerControllerScope::SourceController,
        3 => TriggerControllerScope::AttachedController,
        4 => TriggerControllerScope::OpponentOfSourceController,
        5 => TriggerControllerScope::ChosenPlayer,
        _ => return Err(unknown("trigger_controller_scope", tag)),
    })
}

pub(super) const fn component_kind_tag(value: ComponentKind) -> u8 {
    match value {
        ComponentKind::ComboPiece => 1,
        ComponentKind::MeldPart => 2,
        ComponentKind::MeldResult => 3,
        ComponentKind::Token => 4,
    }
}

pub(super) fn decode_component_kind(tag: u8) -> Result<ComponentKind, ArtifactError> {
    Ok(match tag {
        1 => ComponentKind::ComboPiece,
        2 => ComponentKind::MeldPart,
        3 => ComponentKind::MeldResult,
        4 => ComponentKind::Token,
        _ => return Err(unknown("component_kind", tag)),
    })
}

pub(super) const fn mana_kind_tag(value: ManaKind) -> u8 {
    match value {
        ManaKind::White => 1,
        ManaKind::Blue => 2,
        ManaKind::Black => 3,
        ManaKind::Red => 4,
        ManaKind::Green => 5,
        ManaKind::Colorless => 6,
    }
}

pub(super) fn decode_mana_kind(tag: u8) -> Result<ManaKind, ArtifactError> {
    Ok(match tag {
        1 => ManaKind::White,
        2 => ManaKind::Blue,
        3 => ManaKind::Black,
        4 => ManaKind::Red,
        5 => ManaKind::Green,
        6 => ManaKind::Colorless,
        _ => return Err(unknown("mana_kind", tag)),
    })
}
#[cfg(test)]
#[test]
fn copy_trigger_tag_roundtrips_without_reinterpreting_existing_events() {
    for (event, tag) in [
        (TriggerEventKind::EnlistedAsAttacker, 31),
        (TriggerEventKind::ExertedAsAttacker, 21),
        (TriggerEventKind::CreatureBlocks, 22),
        (TriggerEventKind::SpellCopied, 23),
        (TriggerEventKind::Reflexive, 33),
        (TriggerEventKind::LifeGain, 24),
    ] {
        assert_eq!(event.tag(), tag);
        assert_eq!(trigger_event_tag(event), tag);
        assert_eq!(decode_trigger_event(tag).unwrap(), event);
    }
    assert_eq!(
        decode_trigger_event(25).unwrap(),
        TriggerEventKind::SagaChapter(0)
    );
    assert_eq!(
        decode_trigger_event(26).unwrap(),
        TriggerEventKind::DungeonRoomEntered(crate::dungeon::DungeonRoomId(0))
    );
    assert_eq!(
        decode_trigger_event(27).unwrap(),
        TriggerEventKind::EvidenceCollected
    );
    assert_eq!(
        decode_trigger_event(28).unwrap(),
        TriggerEventKind::LastCounterRemoved(crate::CounterKind::Time)
    );
    assert_eq!(
        decode_trigger_event(29).unwrap(),
        TriggerEventKind::MiracleRevealed
    );
    assert_eq!(
        decode_trigger_event(32).unwrap(),
        TriggerEventKind::DayNightChanged
    );
    assert_eq!(
        decode_trigger_event(41).unwrap(),
        TriggerEventKind::CountersPlaced(crate::CounterKind::Time)
    );
    assert!(decode_trigger_event(200).is_err());
    assert!(decode_trigger_event(255).is_err());
}
#[cfg(test)]
#[path = "catalog_life_gain_tests.rs"]
pub(super) mod life_gain_tests;

pub(in crate::artifact::catalog) mod dungeons {
    //! Framed dungeon extension leaves the original catalog byte encoding intact.
    use crate::artifact::catalog::{ArtifactError, Decoder, DefinitionCatalog, Encoder};
    use crate::dungeon::{DungeonDefinition, DungeonRoom, DungeonRoomId};
    use std::collections::BTreeMap;

    // A registry collection cannot begin with this count (greater than its bound).
    const MARKER: &[u8; 8] = b"DNGC\x01\0\0\0";

    pub(in crate::artifact::catalog) fn encode(
        catalog: &DefinitionCatalog,
        local: bool,
    ) -> Result<Vec<u8>, ArtifactError> {
        encode_with(
            catalog,
            crate::artifact::catalog::encode_base(catalog, local)?,
        )
    }

    pub(in crate::artifact::catalog) fn encode_with(
        catalog: &DefinitionCatalog,
        base: Vec<u8>,
    ) -> Result<Vec<u8>, ArtifactError> {
        crate::dungeon_catalog::validate(catalog).map_err(|_| ArtifactError::InvalidReference)?;
        if catalog.dungeons.is_empty() {
            return Ok(base);
        }
        let mut encoder = Encoder::default();
        encoder.raw(MARKER);
        encoder.bytes(&base)?;
        encoder.len(catalog.dungeons.len())?;
        for dungeon in catalog.dungeons.values() {
            crate::artifact::catalog::encode_id(&mut encoder, dungeon.card());
            encoder.u16(dungeon.entrance().0);
            encoder.u16(dungeon.bottom().0);
            encoder.len(dungeon.rooms().count())?;
            for room in dungeon.rooms() {
                encoder.string(&room.label)?;
                encoder.u16(room.id.0);
                crate::artifact::catalog::encode_id(&mut encoder, room.ability);
                crate::artifact::catalog::encode_vec(
                    &mut encoder,
                    &room.exits,
                    |encoder, exit| {
                        encoder.u16(exit.0);
                        Ok(())
                    },
                )?;
            }
        }
        Ok(encoder.finish())
    }

    pub(in crate::artifact::catalog) fn decode(
        bytes: &[u8],
        local: bool,
    ) -> Result<DefinitionCatalog, ArtifactError> {
        decode_with(bytes, |base| {
            crate::artifact::catalog::decode_base(base, local)
        })
    }

    pub(in crate::artifact::catalog) fn decode_with(
        bytes: &[u8],
        decode_base: impl FnOnce(&[u8]) -> Result<DefinitionCatalog, ArtifactError>,
    ) -> Result<DefinitionCatalog, ArtifactError> {
        if !bytes.starts_with(MARKER) {
            return decode_base(bytes);
        }
        let mut decoder = Decoder::new(bytes)?;
        decoder.raw(MARKER.len())?;
        let base_length = usize::try_from(decoder.u32()?).map_err(|_| ArtifactError::Capacity)?;
        if base_length > crate::artifact::codec::MAX_SECTION_BYTES {
            return Err(ArtifactError::LimitExceeded);
        }
        let mut catalog = decode_base(decoder.raw(base_length)?)?;
        let diagrams = decoder.vec(|decoder| {
            let card = crate::artifact::catalog::decode_id(decoder)?;
            let entrance = DungeonRoomId(decoder.u16()?);
            let bottom = DungeonRoomId(decoder.u16()?);
            let rooms = decoder.vec(|decoder| {
                Ok(DungeonRoom {
                    label: decoder.string()?,
                    id: DungeonRoomId(decoder.u16()?),
                    ability: crate::artifact::catalog::decode_id(decoder)?,
                    exits: decoder.vec(|decoder| Ok(DungeonRoomId(decoder.u16()?)))?,
                })
            })?;
            DungeonDefinition::new(card, entrance, bottom, rooms)
                .map_err(|_| ArtifactError::InvalidReference)
        })?;
        decoder.finish()?;
        let mut by_card = BTreeMap::new();
        for dungeon in diagrams {
            if by_card.insert(dungeon.card(), dungeon).is_some() {
                return Err(ArtifactError::InvalidReference);
            }
        }
        catalog.dungeons = by_card;
        crate::dungeon_catalog::validate(&catalog).map_err(|_| ArtifactError::InvalidReference)?;
        Ok(catalog)
    }

    #[cfg(test)]
    pub(crate) mod tests {
        use super::*;
        use crate::model::RegistryEntry;
        use crate::{AbilityOwner, CardTypeId};

        pub(crate) fn assert_roundtrip() {
            let mut catalog = crate::test_packs::slice().catalog;
            let old = catalog.clone();
            assert_eq!(decode(&encode(&old, true).unwrap(), true).unwrap(), old);
            let face = catalog
                .faces
                .iter()
                .find(|face| {
                    face.abilities.len() == 1
                        && catalog.card(face.card).unwrap().default_face == face.id
                })
                .unwrap()
                .clone();
            let id = catalog
                .registries
                .card_types
                .id_for("Dungeon")
                .unwrap_or_else(|| {
                    let id = CardTypeId::from_index(
                        u32::try_from(catalog.registries.card_types.entries().len()).unwrap(),
                    );
                    let storage =
                        std::sync::Arc::make_mut(&mut catalog.registries.card_types.storage);
                    storage.names.take();
                    storage.entries.push(RegistryEntry {
                        external_id: "Dungeon".into(),
                        schema_version: 1,
                    });
                    storage.by_external_id.insert("Dungeon".into(), id);
                    id
                });
            catalog.faces[face.id.index() as usize].type_line.card_types = [id].into();
            let ability = face.abilities[0];
            let mut trigger = catalog
                .abilities
                .iter()
                .find_map(|value| value.trigger.clone())
                .unwrap();
            trigger.event = crate::TriggerEventKind::DungeonRoomEntered(DungeonRoomId(73));
            trigger.controller_scope = crate::TriggerControllerScope::SourceController;
            trigger.subject = crate::TriggerSubject::Source;
            let room_ability = &mut catalog.abilities[ability.index() as usize];
            room_ability.kind = crate::AbilityKind::Triggered;
            room_ability.active_zones.zones = vec![crate::AbilityZone::Command];
            room_ability.trigger = Some(trigger);
            assert_eq!(
                catalog.ability(ability).unwrap().owner,
                AbilityOwner::Face(face.id)
            );
            let dungeon = DungeonDefinition::new(
                face.card,
                DungeonRoomId(73),
                DungeonRoomId(73),
                vec![DungeonRoom {
                    label: "Generic Printed Room".into(),
                    id: DungeonRoomId(73),
                    ability,
                    exits: Vec::new(),
                }],
            )
            .unwrap();
            catalog.dungeons.insert(face.card, dungeon);
            let bytes = encode(&catalog, true).unwrap();
            let restored = decode(&bytes, true).unwrap();
            assert_eq!(restored, catalog);
            assert_eq!(restored.canonical_hash(), catalog.canonical_hash());
            assert_ne!(old.canonical_hash(), catalog.canonical_hash());
            assert!(decode(&bytes[..bytes.len() - 1], true).is_err());
            let mut trailing = bytes.clone();
            trailing.push(0);
            assert!(decode(&trailing, true).is_err());
            let mut invalid_ability = catalog.clone();
            let other = invalid_ability
                .abilities
                .iter()
                .find(|value| value.owner != AbilityOwner::Face(face.id))
                .unwrap()
                .id;
            invalid_ability.dungeons.insert(
                face.card,
                DungeonDefinition::new(
                    face.card,
                    DungeonRoomId(73),
                    DungeonRoomId(73),
                    vec![DungeonRoom {
                        label: "Same label".into(),
                        id: DungeonRoomId(73),
                        ability: other,
                        exits: vec![],
                    }],
                )
                .unwrap(),
            );
            assert_eq!(
                encode(&invalid_ability, true),
                Err(ArtifactError::InvalidReference)
            );
            catalog.faces[face.id.index() as usize]
                .type_line
                .card_types
                .clear();
            assert_eq!(encode(&catalog, true), Err(ArtifactError::InvalidReference));
        }
    }
}

#[test]
fn final_chapter_observer_tag_is_round_tripped_and_unknown_tags_refused() {
    let event = TriggerEventKind::FinalChapterTriggered;
    assert_eq!(trigger_event_tag(event), 72);
    assert_eq!(event.tag(), 72);
    assert_eq!(decode_trigger_event(72).unwrap(), event);
    assert!(decode_trigger_event(255).is_err());
}

#[cfg(test)]
#[test]
fn finish_voting_has_a_distinct_trigger_tag() {
    let event = TriggerEventKind::FinishVoting;
    assert_eq!(event.tag(), 73);
    assert_eq!(trigger_event_tag(event), 73);
    assert_eq!(decode_trigger_event(73).unwrap(), event);
    assert!(decode_trigger_event(255).is_err());
}
