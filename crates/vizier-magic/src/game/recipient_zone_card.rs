//! What a recipient reads of a card outside the battlefield whose rows state
//! no characteristics, such as the top of a library (rules 113.6 and 613.1).
//! The public static abilities are those of the permanents, the emblems and
//! the card itself. A row of a public zone states the values that the engine
//! derived, so it needs no derivation here.
//!
//! Work: one pass over the permanents, the emblems and the visible library
//! cards for one card.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    CardDefId, FaceDefId, NumberExpr, SelectionPredicateDefinition, StaticZones,
    TargetPredicateInput,
};
use vizier_core::{ObjectId, PlayerId};

use super::cost_spell_filter::AsCast;
use super::evaluator::{PredicateInput, predicate_holds};
use crate::state::characteristics::public_zone::{self, PublicSource};
use crate::state::{CurrentCharacteristics, GameInt, ObjectReference, TypedValue};
use crate::{CardPack, SemanticReferenceGraph};

fn number(value: Option<&NumberExpr>) -> Option<GameInt> {
    if let Some(NumberExpr::Constant(value)) = value {
        Some(GameInt::new(*value))
    } else {
        None
    }
}

/// The source's public choice (rule 607.2d), shared by characteristics
/// and permissions. Other creature type records are unrelated.
pub(super) fn chosen_creature_type(
    designations: &[crate::SemanticDesignation],
) -> Option<vizier_content_magic::SubtypeId> {
    designations.iter().find_map(|designation| {
        if designation.kind == crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION
            && designation.slot == 0
            && let TypedValue::CreatureType(subtype) = designation.value
        {
            Some(subtype)
        } else {
            None
        }
    })
}

/// The values of this face of a card that `owner` has in `zone`, or `None`
/// when the public facts do not settle them.
pub(crate) fn values(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    owner: PlayerId,
    zone: StaticZones,
    face: FaceDefId,
) -> Option<CurrentCharacteristics> {
    let catalog = pack.catalog();
    let face = catalog.face(face)?;
    let definition: CardDefId = face.card;
    // A perpetual record is read by the engine alone.
    if graph.visible_library.iter().any(|card| {
        card.owner == owner && card.definition == definition && !card.perpetual.is_empty()
    }) {
        return None;
    }
    let mut type_line = face.type_line.clone();
    let mut colors = face.colors;
    let mut keywords = face.keywords.clone();
    keywords.sort_unstable();
    keywords.dedup();
    vizier_content_magic::apply_changeling(catalog, &mut type_line, &keywords);
    vizier_content_magic::apply_defined_characteristics(
        catalog,
        &face.abilities,
        &mut type_line,
        &mut colors,
    );
    let mut current = CurrentCharacteristics {
        name: face.name,
        colors,
        type_line,
        abilities: face.abilities.iter().copied().collect(),
        keywords: keywords.into_iter().collect(),
        controller: None,
        power: number(face.power.as_ref()),
        toughness: number(face.toughness.as_ref()),
        base: None,
        loyalty: None,
        defense: None,
        text_substitutions: Vec::new(),
        mana_replacements: Vec::new(),
        landwalk_land_types: Vec::new(),
        landwalk_snow_land_types: Vec::new(),
    };
    let mut sources = vec![PublicSource {
        abilities: &face.abilities,
        controller: owner,
        time: 0,
        chosen_creature_type: None,
        itself: true,
    }];
    for row in &graph.battlefield {
        let (Some(permanent), Some(controller)) =
            (row.permanent.as_ref(), row.characteristics.controller)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        // Changed words in a source change what its text describes.
        if !row.characteristics.text_substitutions.is_empty() {
            return None;
        }
        sources.push(PublicSource {
            abilities: &row.characteristics.abilities,
            controller,
            time: permanent.battlefield_timestamp.0,
            chosen_creature_type: chosen_creature_type(&row.designations),
            itself: false,
        });
    }
    for emblem in graph.zones.iter().flat_map(|zone| &zone.emblems) {
        if let Some(face) = vizier_content_magic::emblem_ability_face(catalog, emblem.definition) {
            sources.push(PublicSource {
                abilities: &face.abilities,
                controller: emblem.owner,
                time: emblem.created_at.0,
                chosen_creature_type: None,
                itself: false,
            });
        }
    }
    let mana_value = pack
        .mana_value(face.id, &std::collections::BTreeMap::new())
        .map(GameInt::get);
    let holds = |definition: &SelectionPredicateDefinition,
                 current: &CurrentCharacteristics,
                 controller: PlayerId|
     -> Option<bool> {
        let card = AsCast::card(pack, current, mana_value, owner, face.id);
        let source = ObjectReference::Live(ObjectId::from_parts(0, 2));
        let inputs = definition
            .inputs
            .iter()
            .map(|input| match input {
                TargetPredicateInput::Source => Some(PredicateInput::Object(&source)),
                TargetPredicateInput::Controller => Some(PredicateInput::Player(controller)),
                TargetPredicateInput::Subtype(subtype) => Some(PredicateInput::Subtype(*subtype)),
                TargetPredicateInput::ChosenX
                | TargetPredicateInput::Counted { .. }
                | TargetPredicateInput::EventPlayer
                | TargetPredicateInput::SourceSuccessor
                | TargetPredicateInput::EventSuccessor
                | TargetPredicateInput::DefendingPlayer
                | TargetPredicateInput::ActivePlayer
                | TargetPredicateInput::EventObject(_)
                | TargetPredicateInput::ControllerGraveyardSize
                | TargetPredicateInput::SourceTimesKicked
                | TargetPredicateInput::ScaledX { .. }
                | TargetPredicateInput::EventAmount => None,
            })
            .collect::<Option<Vec<_>>>()?;
        predicate_holds(
            &card,
            &ObjectReference::Live(ObjectId::from_parts(0, 1)),
            &definition.predicate,
            &inputs,
            &[],
        )
        .ok()
    };
    public_zone::apply(
        catalog,
        &super::command::characteristic_rules(pack),
        zone,
        &mut current,
        &sources,
        &holds,
    )?;
    Some(current)
}
