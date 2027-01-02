#[cfg(test)]
use super::ruleset::{decode_query_kind, query_kind_tag};
use vizier_content_codec::program::{decode_capture, encode_capture};
#[cfg(test)]
use vizier_content_codec::program::{
    decode_duration_kind, decode_schedule_boundary_kind, encode_duration_kind,
    schedule_boundary_kind_tag,
};
#[cfg(test)]
use vizier_rules::{DurationKind, Operation, Register, SelectorKind};
#[path = "catalog_additional_cost_validation.rs"]
mod additional_cost_validation;
use additional_cost_validation::{validate_ability_costs, validate_additional_costs};

use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
use vizier_core::DenseId;
#[cfg(test)]
use vizier_rules::ActionKind;
use vizier_rules::Program;

use super::ArtifactError;
use super::codec::{Decoder, Encoder};
use super::coverage::{decode_layout, layout_tag};
use crate::model::{
    AbilityDefinition, AbilityKind, AbilityLink, AbilityLinkRole, AbilityPrograms, AbilityTrait,
    AbilityZone, ActivationDefinition, AdditionalCostDefinition, CardDefinition, ColorSet,
    ComponentDefinition, FaceDefinition, ManaCostExpr, ManaKind, ManaSymbol, ModeChoiceDefinition,
    ModeDefinition, NumberExpr, NumberVariable, PrintingDefinition, RegistryEntry,
    SemanticRegistries, SemanticRegistry, SourceTapCondition, TargetGroupDefinition,
    TargetPredicate, TokenDefinition, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
    TriggerStep, TypeLine, ZonePredicate,
};
use crate::{ActivationTiming, ComponentKind, DefinitionCatalog};
#[path = "catalog_mana_requirement.rs"]
mod mana_requirement;
#[path = "catalog_variable_maximum.rs"]
mod variable_maximum;

const MAX_NUMBER_DEPTH: usize = 64;
#[path = "catalog_ability_owner.rs"]
mod ability_owner;
#[path = "catalog_activation_condition.rs"]
mod activation_condition;
#[path = "catalog_activation_cost.rs"]
mod activation_cost;
#[path = "catalog_activation_timing.rs"]
mod activation_timing;
#[path = "catalog_additional_cost.rs"]
mod additional_cost;
#[path = "catalog_additional_cost_counters.rs"]
mod additional_cost_counters;
#[path = "catalog_craft.rs"]
mod craft;
#[path = "catalog_display.rs"]
mod display;
#[path = "catalog_target_controller.rs"]
mod target_controller;
#[path = "catalog_target_dependencies.rs"]
mod target_dependencies;
#[path = "catalog_trigger_rule.rs"]
mod trigger_rule;
use target_dependencies::validate_target_dependencies;
#[path = "catalog_adventure_keywords.rs"]
mod adventure_keywords;
#[path = "catalog_converted_cast.rs"]
mod converted_cast;
#[path = "catalog_disturb.rs"]
mod disturb;
use tags::dungeons;
#[path = "catalog_casting_form_references.rs"]
mod casting_form_references;
#[path = "catalog_escape.rs"]
mod escape;
#[path = "catalog_evidence_cost.rs"]
mod evidence_cost;
#[path = "catalog_expansion_code.rs"]
mod expansion_code;
#[path = "catalog_face_codec.rs"]
mod face_codec;
#[path = "catalog_face_keyword_scope.rs"]
mod face_keyword_scope;
#[path = "catalog_finish.rs"]
mod finish;
#[path = "catalog_flashback_costs.rs"]
mod flashback_costs;
#[path = "catalog_freerunning.rs"]
mod freerunning;
#[path = "catalog_gift.rs"]
mod gift;
#[cfg(test)]
#[path = "catalog_gift_tests.rs"]
mod gift_tests;
#[path = "catalog_graveyard_discard.rs"]
mod graveyard_discard;
#[path = "catalog_harmonize.rs"]
mod harmonize;
#[path = "catalog_loyalty.rs"]
mod loyalty;
#[path = "catalog_mana_spend_restriction.rs"]
mod mana_spend_restriction;
#[path = "catalog_mayhem.rs"]
mod mayhem;
#[path = "catalog_mode_choice.rs"]
mod mode_choice;
#[path = "catalog_mutate.rs"]
mod mutate;
#[cfg(test)]
#[path = "catalog_mutate_tests.rs"]
mod mutate_tests;
#[path = "catalog_paid_flash.rs"]
mod paid_flash;
#[path = "catalog_parts.rs"]
pub(in crate::artifact) mod parts;
#[path = "catalog_permanent_condition.rs"]
mod permanent_condition;
#[path = "catalog_prowl.rs"]
mod prowl;
#[path = "catalog_resolution_number.rs"]
mod resolution_number;
#[path = "catalog_spectacle.rs"]
mod spectacle;

#[path = "catalog_subgame.rs"]
mod subgame;
#[path = "catalog_tags.rs"]
mod tags;
#[path = "catalog_target_encode.rs"]
mod target_encode;
#[path = "catalog_token_presentation.rs"]
mod token_presentation;
#[path = "catalog_token_transform.rs"]
mod token_transform;
#[path = "catalog_validation.rs"]
mod validation;
#[path = "catalog_values.rs"]
mod values;
use expansion_code::{decode_expansion_codes, encode_expansion_codes, validate_expansion_codes};
use tags::{
    ability_kind_tag, ability_trait_tag, ability_zone_tag, activation_authority_tag,
    component_kind_tag, counter_kind_tag, decode_ability_kind, decode_ability_trait,
    decode_ability_zone, decode_activation_authority, decode_component_kind, decode_counter_kind,
    decode_mana_kind, decode_source_tap_condition, decode_trigger_controller_scope,
    decode_trigger_event, decode_trigger_step, mana_kind_tag, source_tap_condition_tag,
    trigger_controller_scope_tag, trigger_event_tag, trigger_step_tag, unknown,
};
use validation::{check_id, require_id, require_ids, validate_canonical_ids};
use values::{
    decode_ability_traits, decode_id, decode_ids, decode_link, decode_mana_symbol,
    decode_option_mana_kinds, decode_option_number, decode_program_bindings,
    decode_resolution_object_choice, decode_resolution_payment, decode_resolution_sacrifice,
    decode_static_contribution, decode_target, decode_trigger, decode_type_line, decode_zones,
    encode_ability_traits, encode_id, encode_ids, encode_link, encode_mana_symbol,
    encode_option_colors, encode_option_mana_kinds, encode_option_number, encode_option_string,
    encode_program_bindings, encode_resolution_object_choice, encode_resolution_payment,
    encode_resolution_sacrifice, encode_static_contribution, encode_strings, encode_target,
    encode_trigger, encode_type_line, encode_vec, encode_zones,
};
#[path = "catalog_miracle.rs"]
mod miracle;
#[path = "catalog_sneak_version.rs"]
mod sneak_version;
#[path = "catalog_splice.rs"]
mod splice;
#[cfg(test)]
#[path = "catalog_splice_tests.rs"]
mod splice_tests;
#[path = "catalog_static_selector_version.rs"]
mod static_selector_version;

pub(super) fn encode(catalog: &DefinitionCatalog, local: bool) -> Result<Vec<u8>, ArtifactError> {
    dungeons::encode(catalog, local)
}

pub(in crate::artifact) fn finalize_sparse(
    catalog: &mut DefinitionCatalog,
) -> Result<(), ArtifactError> {
    finish::rebuild_indexes(catalog)?;
    validate_catalog(catalog)?;
    catalog
        .validate_indexes()
        .map_err(|_| ArtifactError::InvalidReference)?;
    crate::validate::catalog_ability_shapes(catalog)
}

fn encode_base(catalog: &DefinitionCatalog, local: bool) -> Result<Vec<u8>, ArtifactError> {
    encode_base_with(catalog, local, true)
}

fn encode_base_with(
    catalog: &DefinitionCatalog,
    local: bool,
    registries: bool,
) -> Result<Vec<u8>, ArtifactError> {
    let mut encoder = Encoder::default();
    let includes_splice = splice::encode_marker(&mut encoder, catalog);
    let includes_keyword_ordinals = face_codec::encode_header(&mut encoder, &catalog.faces);
    let includes_adventure_keywords = adventure_keywords::encode_header(&mut encoder, catalog);
    let includes_converted_cast = converted_cast::encode_header(&mut encoder, &catalog.faces);
    let includes_freerunning = freerunning::encode_header(&mut encoder, &catalog.faces);
    let includes_prowl = prowl::encode_header(&mut encoder, &catalog.faces);
    let includes_harmonize = harmonize::encode_header(&mut encoder, &catalog.faces);
    let includes_spectacle = spectacle::encode_header(&mut encoder, &catalog.faces);
    let includes_mayhem = mayhem::encode_header(&mut encoder, &catalog.faces);
    let includes_disturb = disturb::encode_header(&mut encoder, &catalog.faces);
    let includes_gift = gift::encode_header(&mut encoder, &catalog.faces);
    let includes_miracle = miracle::encode_header(&mut encoder, &catalog.faces);
    let includes_escape = escape::encode_header(&mut encoder, &catalog.faces);
    let includes_graveyard_discard = graveyard_discard::encode_header(&mut encoder, &catalog.faces);
    let includes_flashback_costs = flashback_costs::encode_header(&mut encoder, &catalog.faces);

    let (
        includes_static_supertype,
        includes_kicker,
        includes_flashback,
        includes_suspend,
        includes_madness,
        includes_bestow,
        includes_buyback,
        includes_evoke,
        includes_mutate,
        includes_sneak,
    ) = sneak_version::encode_marker(&mut encoder, catalog);
    let face_features = face_codec::Features::from_flags(
        [
            includes_kicker,
            includes_flashback,
            includes_suspend,
            includes_madness,
            includes_bestow,
            includes_buyback,
            includes_evoke,
            includes_mutate,
            includes_sneak,
        ],
        includes_keyword_ordinals,
    )
    .with_splice(includes_splice);
    if registries {
        encode_registries(&mut encoder, &catalog.registries)?;
    }
    encode_vec(&mut encoder, &catalog.cards, |encoder, card| {
        encode_card(encoder, card, local)
    })?;
    encode_vec(&mut encoder, &catalog.faces, |encoder, face| {
        let card = catalog
            .card(face.card)
            .ok_or(ArtifactError::InvalidReference)?;
        face_codec::encode(
            encoder,
            face,
            face_features,
            face_keyword_scope::separate_keywords(
                card,
                face_keyword_scope::split_keywords(&catalog.registries),
            ),
        )
    })?;
    encode_vec(&mut encoder, &catalog.abilities, |encoder, ability| {
        encode_ability(encoder, ability, includes_static_supertype)
    })?;
    encode_vec(&mut encoder, &catalog.tokens, encode_token)?;
    encode_vec(&mut encoder, &catalog.costs, encode_cost)?;
    encode_vec(&mut encoder, &catalog.programs, |encoder, program| {
        encode_program(encoder, program)
    })?;
    encode_vec(&mut encoder, &catalog.components, encode_component)?;
    encode_vec(&mut encoder, &catalog.printings, encode_printing)?;
    if includes_converted_cast {
        converted_cast::encode(&mut encoder, &catalog.faces)?;
    }
    if let Some(format) = includes_freerunning {
        freerunning::encode(&mut encoder, &catalog.faces, format)?;
    }
    if includes_prowl {
        prowl::encode(&mut encoder, &catalog.faces)?;
    }
    if includes_harmonize {
        harmonize::encode(&mut encoder, &catalog.faces)?;
    }
    if includes_spectacle {
        spectacle::encode(&mut encoder, &catalog.faces)?;
    }
    if includes_mayhem {
        mayhem::encode(&mut encoder, &catalog.faces)?;
    }
    if includes_disturb {
        disturb::encode(&mut encoder, &catalog.faces)?;
    }
    if includes_escape {
        escape::encode(&mut encoder, &catalog.faces)?;
    }
    if includes_gift {
        gift::encode(&mut encoder, &catalog.faces)?;
    }
    if includes_miracle {
        miracle::encode(&mut encoder, &catalog.faces)?;
    }
    if includes_adventure_keywords {
        adventure_keywords::encode(&mut encoder, catalog)?;
    }
    if includes_graveyard_discard {
        graveyard_discard::encode(&mut encoder, &catalog.faces)?;
    }
    if includes_flashback_costs {
        flashback_costs::encode(&mut encoder, &catalog.faces)?;
    }
    // Only the rows of a release part come without the registries.
    token_presentation::encode(&mut encoder, &catalog.tokens, !registries)?;
    Ok(encoder.finish())
}
pub(super) fn decode(bytes: &[u8], local: bool) -> Result<DefinitionCatalog, ArtifactError> {
    dungeons::decode(bytes, local)
}

fn decode_base(bytes: &[u8], local: bool) -> Result<DefinitionCatalog, ArtifactError> {
    let parts = decode_base_parts(bytes, local, None)?;
    finish::decoded_catalog(parts)
}

fn decode_base_parts(
    bytes: &[u8],
    local: bool,
    registries: Option<&SemanticRegistries>,
) -> Result<finish::DecodedCatalogParts, ArtifactError> {
    let (includes_splice, bytes) = splice::payload(bytes);
    let mut decoder = Decoder::new(bytes)?;
    let (includes_keyword_ordinals, bytes) = face_codec::decode_header(&mut decoder, bytes)?;
    let (includes_adventure_keywords, bytes) =
        adventure_keywords::decode_header(&mut decoder, bytes)?;
    let (includes_converted_cast, bytes) = converted_cast::decode_header(&mut decoder, bytes)?;
    let (includes_freerunning, bytes) = freerunning::decode_header(&mut decoder, bytes)?;
    let (includes_prowl, bytes) = prowl::decode_header(&mut decoder, bytes)?;
    let (includes_harmonize, bytes) = harmonize::decode_header(&mut decoder, bytes)?;
    let (includes_spectacle, bytes) = spectacle::decode_header(&mut decoder, bytes)?;
    let (includes_mayhem, bytes) = mayhem::decode_header(&mut decoder, bytes)?;
    let (includes_disturb, bytes) = disturb::decode_header(&mut decoder, bytes)?;
    let (includes_gift, bytes) = gift::decode_header(&mut decoder, bytes)?;
    let (includes_miracle, bytes) = miracle::decode_header(&mut decoder, bytes)?;
    let (includes_escape, bytes) = escape::decode_header(&mut decoder, bytes)?;
    let (includes_graveyard_discard, bytes) =
        graveyard_discard::decode_header(&mut decoder, bytes)?;
    let (includes_flashback_costs, bytes) = flashback_costs::decode_header(&mut decoder, bytes)?;

    let (
        includes_required_supertypes,
        includes_static_supertype,
        includes_kicker,
        includes_flashback,
        includes_suspend,
        includes_madness,
        includes_bestow,
        includes_buyback,
        includes_evoke,
        includes_mutate,
        includes_sneak,
    ) = sneak_version::decode_marker(&mut decoder, bytes)?;
    let face_features = face_codec::Features::from_flags(
        [
            includes_kicker,
            includes_flashback,
            includes_suspend,
            includes_madness,
            includes_bestow,
            includes_buyback,
            includes_evoke,
            includes_mutate,
            includes_sneak,
        ],
        includes_keyword_ordinals,
    )
    .with_splice(includes_splice);
    let registries = match registries {
        Some(registries) => registries.clone(),
        None => decode_registries(&mut decoder)?,
    };
    let cards = decoder.vec(|decoder| decode_card(decoder, local))?;

    let mut faces = decoder.vec(|decoder| {
        face_codec::decode(
            decoder,
            face_features,
            &cards,
            face_keyword_scope::split_keywords(&registries),
        )
    })?;
    if includes_keyword_ordinals && faces.iter().all(|face| face.keyword_ordinals.is_empty()) {
        return Err(ArtifactError::InvalidReference);
    }

    let abilities = decoder.vec(|decoder| {
        decode_ability(
            decoder,
            includes_required_supertypes,
            includes_static_supertype,
        )
    })?;
    let mut tokens = decoder.vec(decode_token)?;
    let costs = decoder.vec(decode_cost)?;
    let programs = decoder.vec(decode_program)?;
    let components = decoder.vec(decode_component)?;
    let printings = decoder.vec(decode_printing)?;
    if includes_converted_cast {
        converted_cast::decode(&mut decoder, &mut faces)?;
    }
    if let Some(format) = includes_freerunning {
        freerunning::decode(&mut decoder, &mut faces, format)?;
    }
    if includes_prowl {
        prowl::decode(&mut decoder, &mut faces)?;
    }
    if includes_harmonize {
        harmonize::decode(&mut decoder, &mut faces)?;
    }
    if includes_spectacle {
        spectacle::decode(&mut decoder, &mut faces)?;
    }
    if includes_mayhem {
        mayhem::decode(&mut decoder, &mut faces)?;
    }
    if includes_disturb {
        disturb::decode(&mut decoder, &mut faces)?;
    }
    if includes_escape {
        escape::decode(&mut decoder, &mut faces)?;
    }
    if includes_gift {
        gift::decode(&mut decoder, &mut faces)?;
    }
    if includes_miracle {
        miracle::decode(&mut decoder, &mut faces)?;
    }
    if includes_adventure_keywords {
        adventure_keywords::decode(&mut decoder, &cards, &mut faces)?;
    }
    if includes_graveyard_discard {
        graveyard_discard::decode(&mut decoder, &mut faces)?;
    }
    if includes_flashback_costs {
        flashback_costs::decode(&mut decoder, &mut faces)?;
    }
    token_presentation::decode(&mut decoder, &mut tokens)?;
    decoder.finish()?;
    Ok(finish::DecodedCatalogParts {
        registries,
        cards,
        faces,
        abilities,
        tokens,
        costs,
        programs,
        components,
        printings,
    })
}
pub(super) fn encode_registries(
    encoder: &mut Encoder,
    registries: &SemanticRegistries,
) -> Result<(), ArtifactError> {
    encode_registry(encoder, &registries.supertypes)?;
    encode_registry(encoder, &registries.card_types)?;
    encode_registry(encoder, &registries.subtypes)?;
    encode_registry(encoder, &registries.keywords)?;
    encode_registry(encoder, &registries.mechanics)?;
    encode_registry(encoder, &registries.card_names)
}
pub(super) fn decode_registries(
    decoder: &mut Decoder<'_>,
) -> Result<SemanticRegistries, ArtifactError> {
    Ok(SemanticRegistries {
        supertypes: decode_registry(decoder)?,
        card_types: decode_registry(decoder)?,
        subtypes: decode_registry(decoder)?,
        keywords: decode_registry(decoder)?,
        mechanics: decode_registry(decoder)?,
        card_names: decode_registry(decoder)?,
    })
}
fn encode_registry<K>(
    encoder: &mut Encoder,
    registry: &SemanticRegistry<K>,
) -> Result<(), ArtifactError> {
    encoder.len(registry.entries().len())?;
    for entry in registry.entries() {
        encoder.string(&entry.external_id)?;
        encoder.u32(entry.schema_version);
    }
    Ok(())
}
fn decode_registry<K>(decoder: &mut Decoder<'_>) -> Result<SemanticRegistry<K>, ArtifactError> {
    let entries = decoder.vec(|decoder| {
        Ok(RegistryEntry {
            external_id: decoder.string()?,
            schema_version: decoder.u32()?,
        })
    })?;
    let mut by_external_id = BTreeMap::new();
    for (index, entry) in entries.iter().enumerate() {
        let index = u32::try_from(index).map_err(|_| ArtifactError::Capacity)?;
        if by_external_id
            .insert(entry.external_id.clone(), DenseId::from_index(index))
            .is_some()
            || entry.schema_version == 0
        {
            return Err(ArtifactError::InvalidReference);
        }
    }
    Ok(SemanticRegistry {
        storage: std::sync::Arc::new(crate::registry_storage::RegistryStorage::new(
            entries,
            by_external_id,
        )),
        marker: PhantomData,
    })
}
fn encode_card(
    encoder: &mut Encoder,
    card: &CardDefinition,
    local: bool,
) -> Result<(), ArtifactError> {
    encode_id(encoder, card.id);
    encoder.string(&card.oracle_id)?;
    if local {
        super::local_identity::encode(encoder, card.local_id.as_ref())?;
    }
    encode_expansion_codes(encoder, &card.original_set_codes)?;
    encode_id(encoder, card.name);
    encoder.u8(layout_tag(card.layout));
    encode_ids(encoder, &card.faces)?;
    encode_id(encoder, card.default_face);
    encoder.u8(card.color_identity.bits());
    encoder.bool(card.color_identity_is_explicit);
    encode_option_mana_kinds(encoder, card.produced_mana.as_deref())?;
    encode_ids(encoder, &card.components)?;
    encode_id(encoder, card.printing);
    encode_ids(encoder, &card.keywords)?;
    encoder.len(card.deck_restrictions.len())?;
    for restriction in &card.deck_restrictions {
        encoder.u8(match restriction {
            crate::CardDeckRestriction::RequiresAnte => 1,
            crate::CardDeckRestriction::CanBeCommander => 2,
            crate::CardDeckRestriction::UnlimitedCopies => 3,
            crate::CardDeckRestriction::Partner(crate::PartnerAbility::Partner) => 4,
            crate::CardDeckRestriction::Partner(crate::PartnerAbility::CharacterSelect) => 5,
            crate::CardDeckRestriction::Partner(crate::PartnerAbility::FatherAndSon) => 6,
            crate::CardDeckRestriction::Partner(crate::PartnerAbility::FriendsForever) => 7,
            crate::CardDeckRestriction::Partner(crate::PartnerAbility::Survivors) => 8,
            crate::CardDeckRestriction::Partner(crate::PartnerAbility::With(_)) => 9,
            crate::CardDeckRestriction::Partner(crate::PartnerAbility::ChooseBackground) => 10,
            crate::CardDeckRestriction::Partner(crate::PartnerAbility::DoctorsCompanion) => 11,
            crate::CardDeckRestriction::CommanderPair(_) => 12,
            crate::CardDeckRestriction::CommanderDeck(_) => 13,
            crate::CardDeckRestriction::CopyLimit(_) => 14,
            crate::CardDeckRestriction::AttractionLights(_) => 15,
        });
        if let crate::CardDeckRestriction::CopyLimit(limit) = restriction {
            encoder.u8(*limit);
        }
        if let crate::CardDeckRestriction::AttractionLights(lights) = restriction {
            encoder.u8(*lights);
        }
        if let crate::CardDeckRestriction::CommanderPair(pairing) = restriction {
            encoder.u8(pairing.code());
        }
        if let crate::CardDeckRestriction::CommanderDeck(allowance) = restriction {
            encoder.u8(allowance.code());
        }
        if let crate::CardDeckRestriction::Partner(crate::PartnerAbility::With(name)) = restriction
        {
            encode_id(encoder, *name);
        }
    }
    encoder.len(card.casting_restrictions.len())?;
    for restriction in &card.casting_restrictions {
        encoder.u8(match restriction {
            crate::CardCastingRestriction::DeclareBlockersStep => 2,
            crate::CardCastingRestriction::CombatBeforeBlockers => 3,
            crate::CardCastingRestriction::BeforeCombatDamage => 4,
            crate::CardCastingRestriction::NoPermanentNamedOnBattlefield => 9,
            crate::CardCastingRestriction::NoUntappedPermanentTargets => 12,
            crate::CardCastingRestriction::NoUntappedCreatureTargets => 13,
            crate::CardCastingRestriction::FlashIfTargetsControlledPermanent => 14,
        });
    }
    Ok(())
}
const fn partner(form: crate::PartnerAbility) -> crate::CardDeckRestriction {
    crate::CardDeckRestriction::Partner(form)
}

fn decode_card(decoder: &mut Decoder<'_>, local: bool) -> Result<CardDefinition, ArtifactError> {
    Ok(CardDefinition {
        id: decode_id(decoder)?,
        oracle_id: decoder.string()?,
        local_id: if local {
            super::local_identity::decode(decoder)?
        } else {
            None
        },
        original_set_codes: decode_expansion_codes(decoder)?,
        name: decode_id(decoder)?,
        layout: decode_layout(decoder.u8()?)?,
        faces: decode_ids(decoder)?,
        default_face: decode_id(decoder)?,
        color_identity: ColorSet::from_bits(decoder.u8()?)
            .map_err(|_| ArtifactError::InvalidReference)?,
        color_identity_is_explicit: decoder.bool()?,
        produced_mana: decode_option_mana_kinds(decoder)?,
        components: decode_ids(decoder)?,
        printing: decode_id(decoder)?,
        keywords: decode_ids(decoder)?,
        deck_restrictions: decoder
            .vec(|decoder| match decoder.u8()? {
                1 => Ok(crate::CardDeckRestriction::RequiresAnte),
                2 => Ok(crate::CardDeckRestriction::CanBeCommander),
                3 => Ok(crate::CardDeckRestriction::UnlimitedCopies),
                4 => Ok(partner(crate::PartnerAbility::Partner)),
                5 => Ok(partner(crate::PartnerAbility::CharacterSelect)),
                6 => Ok(partner(crate::PartnerAbility::FatherAndSon)),
                7 => Ok(partner(crate::PartnerAbility::FriendsForever)),
                8 => Ok(partner(crate::PartnerAbility::Survivors)),
                9 => Ok(partner(crate::PartnerAbility::With(decode_id(decoder)?))),
                10 => Ok(partner(crate::PartnerAbility::ChooseBackground)),
                11 => Ok(partner(crate::PartnerAbility::DoctorsCompanion)),
                12 => {
                    let code = decoder.u8()?;
                    crate::CommanderPairing::from_code(code)
                        .map(crate::CardDeckRestriction::CommanderPair)
                        .ok_or_else(|| unknown("commander_pairing", code))
                }
                13 => {
                    let code = decoder.u8()?;
                    crate::CommanderAllowance::from_code(code)
                        .map(crate::CardDeckRestriction::CommanderDeck)
                        .ok_or_else(|| unknown("commander_allowance", code))
                }
                14 => Ok(crate::CardDeckRestriction::CopyLimit(decoder.u8()?)),
                15 => Ok(crate::CardDeckRestriction::AttractionLights(decoder.u8()?)),
                tag => Err(unknown("card_deck_restriction", tag)),
            })?
            .into_iter()
            .collect(),
        casting_restrictions: decoder
            .vec(|decoder| match decoder.u8()? {
                2 => Ok(crate::CardCastingRestriction::DeclareBlockersStep),
                3 => Ok(crate::CardCastingRestriction::CombatBeforeBlockers),
                4 => Ok(crate::CardCastingRestriction::BeforeCombatDamage),
                9 => Ok(crate::CardCastingRestriction::NoPermanentNamedOnBattlefield),
                12 => Ok(crate::CardCastingRestriction::NoUntappedPermanentTargets),
                13 => Ok(crate::CardCastingRestriction::NoUntappedCreatureTargets),
                14 => Ok(crate::CardCastingRestriction::FlashIfTargetsControlledPermanent),
                tag => Err(unknown("card_casting_restriction", tag)),
            })?
            .into_iter()
            .collect(),
    })
}

/// The definitions that a conjure of an ability makes. One is written as
/// its identity; several are a marker, their number and each identity.
mod conjured_definitions {
    use super::{ArtifactError, Decoder, Encoder, decode_id, encode_id};
    use crate::CardDefId;

    const SEVERAL: u32 = u32::MAX;

    pub(super) fn encode(
        encoder: &mut Encoder,
        definitions: &[CardDefId],
    ) -> Result<(), ArtifactError> {
        if definitions.len() > 1 {
            encode_id(encoder, CardDefId::from_index(SEVERAL));
            let count = u8::try_from(definitions.len()).ok();
            encoder.u8(count.ok_or(ArtifactError::InvalidReference)?);
        }
        for definition in definitions {
            encode_id(encoder, *definition);
        }
        Ok(())
    }

    pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<Vec<CardDefId>, ArtifactError> {
        let first: CardDefId = decode_id(decoder)?;
        if first.index() != SEVERAL {
            return Ok(vec![first]);
        }
        let count = decoder.u8()?;
        if count < 2 {
            return Err(ArtifactError::InvalidReference);
        }
        (0..count).map(|_| decode_id(decoder)).collect()
    }
}

fn encode_ability(
    encoder: &mut Encoder,
    ability: &AbilityDefinition,
    includes_static_supertype: bool,
) -> Result<(), ArtifactError> {
    encode_id(encoder, ability.id);
    ability_owner::encode(encoder, ability.owner);
    encoder.u32(ability.ordinal);
    let kind = ability_kind_tag(ability.kind);
    encoder.u8(kind
        | (u8::from(ability.trigger_rule.is_some()) << 5)
        | (u8::from(!ability.named_conjure_definitions.is_empty()) << 6)
        | (u8::from(ability.emblem_definition.is_some()) << 7));
    if let Some(definition) = ability.emblem_definition {
        encode_id(encoder, definition);
    }
    conjured_definitions::encode(encoder, &ability.named_conjure_definitions)?;
    encode_zones(encoder, &ability.active_zones)?;
    encoder.option(ability.activation.as_ref(), |encoder, activation| {
        encoder.option(activation.mana_cost.as_ref(), |encoder, cost| {
            encode_id(encoder, *cost);
            Ok(())
        })?;
        if let Some(stated) = activation.variable_mana_cost_value {
            encoder.u8(if stated.of_exiled_card { 4 } else { 3 });
            encode_id(encoder, stated.value.program);
            encoder.u16(stated.value.register);
            encoder.bool(activation.taps_source);
        }
        match activation.variable_mana_cost_counter {
            _ if activation.variable_mana_cost_value.is_some() => {}
            Some(counter) => {
                encoder.u8(2);
                encoder.u8(counter_kind_tag(counter));
                encoder.bool(activation.taps_source);
            }
            None => encoder.bool(activation.taps_source),
        }
        encoder.u8(match activation.source_disposition {
            crate::ActivationSourceDisposition::None => 0,
            crate::ActivationSourceDisposition::Sacrifice => 1,
            crate::ActivationSourceDisposition::Exile => 2,
            crate::ActivationSourceDisposition::Discard => 3,
            crate::ActivationSourceDisposition::Cycle => 4,
        });
        encoder.option(activation.source_counter_cost.as_ref(), |encoder, cost| {
            encoder.u8(counter_kind_tag(cost.counter));
            encoder.u32(cost.count);
            Ok(())
        })?;
        let flags = u8::from(activation.is_mana_ability)
            | (u8::from(activation.notes_mana_kind_slot.is_some()) << 1)
            | match activation.dynamic_mana_cost {
                None => 0,
                Some(crate::ActivationManaCost::AttachedObjectManaCost) => 4,
                // The flags are full. A waterbend cost has a mana cost, and
                // a cost equal to a mana value has none.
                Some(
                    crate::ActivationManaCost::Waterbend
                    | crate::ActivationManaCost::SourceObjectManaValue,
                ) => 8,
                Some(crate::ActivationManaCost::SourceObjectManaCost) => 12,
            }
            | (u8::from(activation.loyalty_cost.is_some()) << 4)
            | (u8::from(activation.untaps_source) << 5)
            | (u8::from(activation.cost_adjustment.is_some()) << 6)
            | (u8::from(activation.mana_colors_among.is_some()) << 7);
        encoder.u8(flags);
        if let Some(predicate) = &activation.mana_colors_among {
            values::encode_target_predicate(encoder, predicate)?;
        }
        if let Some(adjustment) = activation.cost_adjustment {
            activation_cost::encode(encoder, adjustment);
        }
        if let Some(cost) = activation.loyalty_cost {
            loyalty::encode(encoder, cost);
        }
        if let Some(slot) = activation.notes_mana_kind_slot {
            encoder.u16(slot);
        }
        encode_vec(encoder, &activation.mana_kind_choices, |encoder, kind| {
            encoder.u8(mana_kind_tag(*kind));
            Ok(())
        })?;
        mana_spend_restriction::encode(encoder, &activation.mana_spend_restrictions)?;
        activation_timing::encode(encoder, activation.timing);
        activation_condition::encode(encoder, &activation.conditions)?;
        encoder.u8(match activation.tracking {
            crate::ActivationTracking::Exhaust => 7,
            crate::ActivationTracking::None => 1,
            crate::ActivationTracking::ThisAbilityThisTurn => 2,
            crate::ActivationTracking::OnceEachTurn => 3,
            crate::ActivationTracking::OncePerObject => 8,
            crate::ActivationTracking::PowerUp => 6,
            crate::ActivationTracking::AtMostEachTurn(_) => 4,
            crate::ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(_) => 5,
        });
        if let crate::ActivationTracking::AtMostEachTurn(count) = activation.tracking {
            encoder.u32(count);
        }
        if let crate::ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(land_type) =
            activation.tracking
        {
            encoder.u8(land_type.runtime_bit());
        }
        encoder.u8(activation_authority_tag(activation.authority));
        Ok(())
    })?;
    encode_vec(encoder, &ability.additional_costs, additional_cost::encode)?;
    encoder.option(
        ability.target_count_cost_increase.as_ref(),
        |encoder, increase| {
            encoder.u16(increase.free_targets);
            encode_id(encoder, increase.cost);
            Ok(())
        },
    )?;
    mana_requirement::encode(
        encoder,
        ability.variable_mana_requirement,
        ability.variable_mana_life_gain_bound,
    )?;
    encoder.option(ability.variable_maximum.as_ref(), |encoder, maximum| {
        variable_maximum::encode(encoder, *maximum);
        Ok(())
    })?;
    encoder.option(ability.trigger.as_deref(), encode_trigger)?;
    if let Some(rule) = ability.trigger_rule.as_deref() {
        trigger_rule::encode(encoder, rule)?;
    }
    encode_resolution_payment(encoder, ability.resolution_payment.as_deref())?;
    encode_resolution_sacrifice(encoder, ability.resolution_sacrifice.as_deref())?;
    encode_resolution_object_choice(encoder, ability.resolution_object_choice.as_deref())?;
    resolution_number::encode_choice(encoder, ability.resolution_number_choice.as_deref())?;
    subgame::encode(encoder, ability.resolution_subgame.as_ref())?;
    encode_vec(encoder, &ability.resolution_objects, |encoder, object| {
        match object {
            crate::ResolutionObjectDefinition::Source => encoder.u8(1),
            crate::ResolutionObjectDefinition::TargetGroup(group) => {
                encoder.u8(2);
                encoder.u16(*group);
            }
        }
        Ok(())
    })?;
    mana_spend_restriction::encode(encoder, &ability.resolution_mana_spend_restrictions)?;
    encode_vec(
        encoder,
        &ability.static_contributions,
        |encoder, contribution| {
            encode_static_contribution(encoder, contribution, includes_static_supertype)
        },
    )?;
    encode_vec(encoder, &ability.targets, encode_target)?;
    encoder.option(ability.mode_choice.as_deref(), mode_choice::encode)?;
    encode_ability_traits(encoder, &ability.traits)?;
    encode_vec(encoder, &ability.captures, |encoder, value| {
        encode_capture(encoder, *value)
    })?;
    encoder.option(ability.link.as_ref(), |encoder, value| {
        encode_link(encoder, *value)
    })?;
    encode_ids(encoder, &ability.token_definitions)?;
    encode_id(encoder, ability.mechanic);
    encode_program_bindings(encoder, &ability.programs)?;
    // A trailing section: a row without a body encodes as before. The byte 2
    // is no presence byte of the display template that follows.
    if let Some(body) = ability.programs.event_body {
        encoder.u8(EVENT_BODY_MARKER);
        encode_id(encoder, body);
    }
    display::encode(encoder, ability.display.as_deref())
}

const EVENT_BODY_MARKER: u8 = 2;

/// The body of a replaced event, if the row has the section.
fn decode_event_body(decoder: &mut Decoder<'_>) -> Result<Option<crate::ProgramId>, ArtifactError> {
    if decoder.clone().u8()? != EVENT_BODY_MARKER {
        return Ok(None);
    }
    decoder.u8()?;
    decode_id(decoder).map(Some)
}
fn decode_ability(
    decoder: &mut Decoder<'_>,
    includes_required_supertypes: bool,
    includes_static_supertype: bool,
) -> Result<AbilityDefinition, ArtifactError> {
    let mut life_gain_bound = None;
    let id = decode_id(decoder)?;
    let owner = ability_owner::decode(decoder)?;
    let ordinal = decoder.u32()?;
    let kind_flags = decoder.u8()?;
    let kind = decode_ability_kind(kind_flags & 0x1f)?;
    let emblem_definition = (kind_flags & 0x80 != 0)
        .then(|| decode_id(decoder))
        .transpose()?;
    let named_conjure_definitions = if kind_flags & 0x40 != 0 {
        conjured_definitions::decode(decoder)?
    } else {
        Vec::new()
    };
    Ok(AbilityDefinition {
        id,
        owner,
        ordinal,
        kind,
        emblem_definition,
        named_conjure_definitions,
        active_zones: decode_zones(decoder)?,
        activation: decoder
            .option(|decoder| {
                let mana_cost = decoder.option(decode_id)?;
                let activation_marker = decoder.u8()?;
                let mut variable_mana_cost_value = None;
                let (variable_mana_cost_counter, taps_source) = match activation_marker {
                    0 => (None, false),
                    1 => (None, true),
                    2 => (Some(decode_counter_kind(decoder.u8()?)?), decoder.bool()?),
                    marker @ (3 | 4) => {
                        variable_mana_cost_value = Some(crate::StatedX {
                            value: crate::StaticContributionValue {
                                program: decode_id(decoder)?,
                                register: decoder.u16()?,
                            },
                            of_exiled_card: marker == 4,
                        });
                        (None, decoder.bool()?)
                    }
                    tag => return Err(unknown("activation marker", tag)),
                };
                let source_disposition = match decoder.u8()? {
                    0 => crate::ActivationSourceDisposition::None,
                    1 => crate::ActivationSourceDisposition::Sacrifice,
                    2 => crate::ActivationSourceDisposition::Exile,
                    3 => crate::ActivationSourceDisposition::Discard,
                    4 => crate::ActivationSourceDisposition::Cycle,
                    tag => return Err(unknown("activation source disposition", tag)),
                };
                let source_counter_cost = decoder.option(|decoder| {
                    Ok(crate::SourceCounterCostDefinition {
                        counter: decode_counter_kind(decoder.u8()?)?,
                        count: decoder.u32()?,
                    })
                })?;
                let flags = decoder.u8()?;
                let mana_colors_among = (flags & 128 != 0)
                    .then(|| values::decode_target_predicate(decoder))
                    .transpose()?;
                let cost_adjustment = (flags & 64 != 0)
                    .then(|| activation_cost::decode(decoder))
                    .transpose()?;
                let loyalty_cost = (flags & 16 != 0)
                    .then(|| loyalty::decode(decoder))
                    .transpose()?;
                let notes_mana_kind_slot = (flags & 2 != 0).then(|| decoder.u16()).transpose()?;
                let dynamic_mana_cost = match flags & 0b1100 {
                    0 => None,
                    4 => Some(crate::ActivationManaCost::AttachedObjectManaCost),
                    8 if mana_cost.is_some() => Some(crate::ActivationManaCost::Waterbend),
                    8 => Some(crate::ActivationManaCost::SourceObjectManaValue),
                    12 => Some(crate::ActivationManaCost::SourceObjectManaCost),
                    tag => return Err(unknown("activation mana cost", tag)),
                };
                Ok(ActivationDefinition {
                    loyalty_cost,
                    mana_cost,
                    dynamic_mana_cost,
                    variable_mana_cost_counter,
                    variable_mana_cost_value,
                    taps_source,
                    untaps_source: flags & (1 << 5) != 0,
                    source_disposition,
                    source_counter_cost,
                    is_mana_ability: flags & 1 != 0,
                    notes_mana_kind_slot,
                    mana_kind_choices: decoder.vec(|decoder| decode_mana_kind(decoder.u8()?))?,
                    mana_spend_restrictions: mana_spend_restriction::decode(decoder)?,
                    timing: activation_timing::decode(decoder)?,
                    conditions: activation_condition::decode(decoder)?,
                    tracking: match decoder.u8()? {
                        1 => crate::ActivationTracking::None,
                        2 => crate::ActivationTracking::ThisAbilityThisTurn,
                        3 => crate::ActivationTracking::OnceEachTurn,
                        6 => crate::ActivationTracking::PowerUp,
                        4 => crate::ActivationTracking::AtMostEachTurn(decoder.u32()?),
                        5 => {
                            let bit = decoder.u8()?;
                            let land_type = crate::BasicLandType::ALL
                                .into_iter()
                                .find(|land_type| land_type.runtime_bit() == bit)
                                .ok_or_else(|| unknown("activation snow land type", bit))?;
                            crate::ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(
                                land_type,
                            )
                        }
                        7 => crate::ActivationTracking::Exhaust,
                        8 => crate::ActivationTracking::OncePerObject,
                        tag => return Err(unknown("activation tracking", tag)),
                    },
                    authority: decode_activation_authority(decoder.u8()?)?,
                    cost_adjustment,
                    mana_colors_among,
                })
            })?
            .map(Box::new),
        additional_costs: decoder.vec(additional_cost::decode)?,
        target_count_cost_increase: decoder.option(|decoder| {
            Ok(crate::TargetCountCostIncreaseDefinition {
                free_targets: decoder.u16()?,
                cost: decode_id(decoder)?,
            })
        })?,
        variable_mana_requirement: mana_requirement::decode(decoder, &mut life_gain_bound)?,
        variable_mana_life_gain_bound: life_gain_bound,
        variable_maximum: decoder.option(variable_maximum::decode)?,
        trigger: decoder
            .option(|decoder| decode_trigger(decoder, includes_required_supertypes))?
            .map(Box::new),
        trigger_rule: (kind_flags & 0x20 != 0)
            .then(|| trigger_rule::decode(decoder))
            .transpose()?
            .map(Box::new),
        resolution_payment: decode_resolution_payment(decoder)?.map(Box::new),
        resolution_sacrifice: decode_resolution_sacrifice(decoder)?.map(Box::new),
        resolution_object_choice: decode_resolution_object_choice(decoder)?.map(Box::new),
        resolution_number_choice: resolution_number::decode_choice(decoder)?.map(Box::new),
        resolution_subgame: subgame::decode(decoder)?,
        resolution_objects: decoder.vec(|decoder| match decoder.u8()? {
            1 => Ok(crate::ResolutionObjectDefinition::Source),
            2 => Ok(crate::ResolutionObjectDefinition::TargetGroup(
                decoder.u16()?,
            )),
            tag => Err(unknown("resolution object", tag)),
        })?,
        resolution_mana_spend_restrictions: mana_spend_restriction::decode(decoder)?,
        static_contributions: decoder.vec(|decoder| {
            decode_static_contribution(
                decoder,
                includes_required_supertypes,
                includes_static_supertype,
            )
        })?,
        targets: decoder.vec(decode_target)?,
        mode_choice: decoder.option(mode_choice::decode)?.map(Box::new),
        traits: decode_ability_traits(decoder)?,
        captures: decoder.vec(decode_capture)?,
        link: decoder.option(decode_link)?,
        token_definitions: decode_ids(decoder)?,
        mechanic: decode_id(decoder)?,
        programs: {
            let mut programs = decode_program_bindings(decoder)?;
            programs.event_body = decode_event_body(decoder)?;
            programs
        },
        display: display::decode(decoder)?,
    })
}
fn encode_token(encoder: &mut Encoder, token: &TokenDefinition) -> Result<(), ArtifactError> {
    encode_id(encoder, token.id);
    encode_id(encoder, token.name);
    encode_id(encoder, token.mana_cost);
    encoder.u8(token.colors.bits());
    encode_type_line(encoder, &token.type_line)?;
    encode_option_number(encoder, token.power.as_ref())?;
    encode_option_number(encoder, token.toughness.as_ref())?;
    encode_ids(encoder, &token.abilities)?;
    encode_ids(encoder, &token.keywords)?;
    Ok(())
}
fn decode_token(decoder: &mut Decoder<'_>) -> Result<TokenDefinition, ArtifactError> {
    Ok(TokenDefinition {
        transform_into: None,
        id: decode_id(decoder)?,
        name: decode_id(decoder)?,
        mana_cost: decode_id(decoder)?,
        colors: ColorSet::from_bits(decoder.u8()?).map_err(|_| ArtifactError::InvalidReference)?,
        printed_colors: Vec::new(),
        type_line: decode_type_line(decoder)?,
        power: decode_option_number(decoder)?,
        toughness: decode_option_number(decoder)?,
        loyalty: None,
        abilities: decode_ids(decoder)?,
        keywords: decode_ids(decoder)?,
        abilities_as_sentence: false,
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
    })
}
fn encode_cost(encoder: &mut Encoder, cost: &ManaCostExpr) -> Result<(), ArtifactError> {
    encode_vec(encoder, &cost.symbols, encode_mana_symbol)
}
fn decode_cost(decoder: &mut Decoder<'_>) -> Result<ManaCostExpr, ArtifactError> {
    Ok(ManaCostExpr {
        symbols: decoder.vec(decode_mana_symbol)?,
    })
}

fn encode_component(
    encoder: &mut Encoder,
    component: &ComponentDefinition,
) -> Result<(), ArtifactError> {
    encode_id(encoder, component.id);
    encode_id(encoder, component.card);
    encoder.string(&component.external_id)?;
    encoder.u8(component_kind_tag(component.kind));
    encode_id(encoder, component.name);
    encoder.string(&component.type_line)?;
    encode_option_string(encoder, component.source_uri.as_deref())
}
fn decode_component(decoder: &mut Decoder<'_>) -> Result<ComponentDefinition, ArtifactError> {
    Ok(ComponentDefinition {
        id: decode_id(decoder)?,
        card: decode_id(decoder)?,
        external_id: decoder.string()?,
        kind: decode_component_kind(decoder.u8()?)?,
        name: decode_id(decoder)?,
        type_line: decoder.string()?,
        source_uri: decoder.option(Decoder::string)?,
    })
}
fn encode_printing(
    encoder: &mut Encoder,
    printing: &PrintingDefinition,
) -> Result<(), ArtifactError> {
    encode_id(encoder, printing.id);
    encode_id(encoder, printing.card);
    encoder.u32(printing.source_schema_version);
    encode_option_string(encoder, printing.printing_id.as_deref())?;
    encode_option_string(encoder, printing.set_code.as_deref())?;
    encode_option_string(encoder, printing.collector_number.as_deref())?;
    encode_strings(encoder, &printing.games)?;
    encode_option_string(encoder, printing.source_uri.as_deref())
}
fn decode_printing(decoder: &mut Decoder<'_>) -> Result<PrintingDefinition, ArtifactError> {
    Ok(PrintingDefinition {
        id: decode_id(decoder)?,
        card: decode_id(decoder)?,
        source_schema_version: decoder.u32()?,
        printing_id: decoder.option(Decoder::string)?,
        set_code: decoder.option(Decoder::string)?,
        collector_number: decoder.option(Decoder::string)?,
        games: decoder.vec(Decoder::string)?,
        source_uri: decoder.option(Decoder::string)?,
    })
}

#[path = "catalog_reference_validation.rs"]
mod reference_validation;
pub(super) use reference_validation::validate_catalog;

#[path = "catalog_target_validation.rs"]
mod target_validation;
pub(crate) use target_validation::validate_matching_predicate;
use target_validation::{
    validate_target_counts, validate_target_predicate,
    validate_target_predicate_preserving_subtype_order,
};
include!("catalog_test_modules.rs");

fn encode_program(encoder: &mut Encoder, program: &Program) -> Result<(), ArtifactError> {
    super::program::encode_program(encoder, program)
}
fn decode_program(decoder: &mut Decoder<'_>) -> Result<Program, ArtifactError> {
    super::program::decode_program(decoder)
}
#[cfg(test)]
fn encode_operation(
    encoder: &mut Encoder,
    operation: &Operation,
    depth: usize,
) -> Result<(), ArtifactError> {
    super::program::encode_operation(encoder, operation, depth)
}
#[cfg(test)]
fn decode_operation(decoder: &mut Decoder<'_>, depth: usize) -> Result<Operation, ArtifactError> {
    super::program::decode_operation(decoder, depth)
}
