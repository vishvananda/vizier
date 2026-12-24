//! Write the perpetual changes of one instruction into the records of its cards.
//!
//! Work is one row edit for each card of the set.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{AbilityDefId, GrantedKeyword, ManaColor, PermanentType};
use vizier_core::{ObjectId, PlayerId};

use super::core_action_plan::CoreActionSource;
use super::evaluator::RuntimeQueries;
use super::{EngineFault, MagicEngine};
use crate::state::perpetual::PerpetualChange;
use crate::state::{DesignationSet, GameInt, MagicEventKind, ObjectReference, ObjectRole};

/// A change as the program states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum PerpetualRequest {
    PowerToughness {
        power: GameInt,
        toughness: GameInt,
    },
    Keyword(GrantedKeyword),
    GenericCost(GameInt),
    AnyManaToCast,
    BasePower(GameInt),
    BaseToughness(GameInt),
    /// A mask of permanent types.
    CardTypes {
        set: bool,
        mask: u8,
    },
    Subtype(String),
    /// A mask of colors.
    Colors {
        set: bool,
        mask: u8,
    },
    LoseAllAbilities,
    LoseKeyword(GrantedKeyword),
    LoseDoubleTeam,
    /// A companion of the resolving ability, which names it by its ordinal.
    Companion(u32),
    Ability(AbilityDefId),
    Intensify {
        amount: GameInt,
        cards: Intensified,
    },
}

/// Which cards one intensify instruction changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum Intensified {
    /// The cards of the set.
    Listed,
    /// Every card that the controller owns with the definition of the card of
    /// the set.
    Namesakes,
    /// Every Chorus card that the controller owns.
    Chorus,
}

/// The cards that the request changes. A selection by name or by subtype reads
/// every object of the game once, in every zone.
pub(super) fn selected(
    engine: &MagicEngine,
    controller: PlayerId,
    objects: &[ObjectReference],
    request: &PerpetualRequest,
) -> Vec<ObjectReference> {
    let cards = match request {
        PerpetualRequest::Intensify { cards, .. } => *cards,
        PerpetualRequest::PowerToughness { .. }
        | PerpetualRequest::Keyword(_)
        | PerpetualRequest::GenericCost(_)
        | PerpetualRequest::AnyManaToCast
        | PerpetualRequest::BasePower(_)
        | PerpetualRequest::BaseToughness(_)
        | PerpetualRequest::CardTypes { .. }
        | PerpetualRequest::Subtype(_)
        | PerpetualRequest::Colors { .. }
        | PerpetualRequest::LoseAllAbilities
        | PerpetualRequest::LoseKeyword(_)
        | PerpetualRequest::LoseDoubleTeam
        | PerpetualRequest::Companion(_)
        | PerpetualRequest::Ability(_) => Intensified::Listed,
    };
    if cards == Intensified::Listed {
        return objects.to_vec();
    }
    let query = engine.rules_query();
    let definitions = objects
        .iter()
        .filter_map(|reference| {
            query
                .reference_object(reference)?
                .representation
                .card_like()?
                .card_definition()
        })
        .collect::<BTreeSet<_>>();
    let catalog = engine.pack.catalog();
    let chorus = catalog.registries.subtypes.id_for("Chorus");
    let game = engine.state.active_game_id();
    engine
        .state
        .objects()
        .iter()
        .filter(|(id, object)| {
            object.game == game
                && query.object_owner(&ObjectReference::Live(*id)) == Some(controller)
                && object.representation.card_like().is_some_and(|card| {
                    card.card_definition().is_some_and(|definition| {
                        if cards == Intensified::Namesakes {
                            definitions.contains(&definition)
                        } else {
                            catalog
                                .card(definition)
                                .and_then(|card| catalog.face(card.default_face))
                                .zip(chorus)
                                .is_some_and(|(face, chorus)| {
                                    face.type_line.subtypes.contains(&chorus)
                                })
                        }
                    })
                })
        })
        .map(|(id, _)| ObjectReference::Live(id))
        .collect()
}

impl PerpetualRequest {
    fn change(&self, engine: &MagicEngine) -> Option<PerpetualChange> {
        let registries = &engine.pack.catalog().registries;
        let keyword = |keyword: GrantedKeyword| registries.keywords.id_for(keyword.oracle_name());
        Some(match *self {
            Self::PowerToughness { power, toughness } => {
                PerpetualChange::PowerToughness { power, toughness }
            }
            Self::Keyword(granted) => PerpetualChange::Keyword(keyword(granted)?),
            Self::LoseKeyword(lost) => PerpetualChange::LoseKeyword(keyword(lost)?),
            Self::GenericCost(amount) => PerpetualChange::GenericCost(amount),
            Self::AnyManaToCast => PerpetualChange::AnyManaToCast,
            Self::BasePower(power) => PerpetualChange::BasePower(power),
            Self::BaseToughness(toughness) => PerpetualChange::BaseToughness(toughness),
            Self::CardTypes { set, mask } => {
                let mut types = [None; 5];
                for (place, kind) in types.iter_mut().zip(PermanentType::ALL) {
                    if mask & kind.runtime_bit() != 0 {
                        *place = Some(registries.card_types.id_for(kind.oracle_name())?);
                    }
                }
                PerpetualChange::CardTypes { set, types }
            }
            Self::Subtype(ref name) => PerpetualChange::Subtype(registries.subtypes.id_for(name)?),
            Self::Colors { set, mask } => PerpetualChange::Colors {
                set,
                // Both orders are white, blue, black, red, green.
                colors: [
                    ManaColor::White,
                    ManaColor::Blue,
                    ManaColor::Black,
                    ManaColor::Red,
                    ManaColor::Green,
                ]
                .map(|color| mask & color.runtime_bit() != 0),
            },
            Self::LoseAllAbilities => PerpetualChange::LoseAllAbilities,
            Self::LoseDoubleTeam => PerpetualChange::LoseDoubleTeam,
            Self::Ability(ability) => PerpetualChange::Ability(ability),
            Self::Intensify { amount, .. } => PerpetualChange::Intensify(amount),
            // The caller names the companion before it plans the change.
            Self::Companion(_) => return None,
        })
    }
}

/// Name the companion definition that a change gives by its identity.
pub(super) fn named(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    request: &PerpetualRequest,
) -> Result<PerpetualRequest, EngineFault> {
    let PerpetualRequest::Companion(ordinal) = request else {
        return Ok(request.clone());
    };
    let catalog = engine.pack.catalog();
    engine
        .rules_query()
        .reference_object(&source.stack_object)
        .and_then(|object| {
            if let ObjectRole::StackAbility(invocation) = &object.role {
                Some(invocation.definition)
            } else {
                engine.spell_ability(object.id).map(|ability| ability.id)
            }
        })
        .and_then(|ability| catalog.ability(ability))
        .and_then(|ability| catalog.ability_on_owner(ability.owner, *ordinal))
        .map(PerpetualRequest::Ability)
        .ok_or(EngineFault::AbilityDefinition)
}

/// The record is on the physical card: a card that left the zone where the
/// set found it takes the change where it is now.
pub(super) fn plan(
    engine: &MagicEngine,
    objects: &[ObjectReference],
    request: &PerpetualRequest,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let change = request
        .change(engine)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    // An earlier instruction of this batch may have edited the same rows.
    let mut edited = BTreeMap::<ObjectId, DesignationSet>::new();
    for mutation in mutations.iter() {
        if let MagicEventKind::ObjectDesignationsChanged { object, after, .. } = mutation {
            edited.insert(*object, after.clone());
        }
    }
    let mut seen = BTreeSet::new();
    let query = engine.rules_query();
    for reference in objects {
        let Some(ObjectReference::Live(object)) = query.current_reference(reference) else {
            continue;
        };
        let Some(state) = engine.state.objects().get(object) else {
            continue;
        };
        if state.representation.card_like().is_none() || !seen.insert(object) {
            continue;
        }
        let before = edited
            .remove(&object)
            .unwrap_or_else(|| state.designations.clone());
        let mut after = before.clone();
        change
            .record(&mut after, engine.state.next_timestamp)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        if after != before {
            mutations.push(MagicEventKind::ObjectDesignationsChanged {
                object,
                before,
                after,
            });
        }
    }
    Ok(())
}
