//! Authoring attachment relationships through the native relation and rule owners.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{MagicEngine, PositionEditError, SemanticSetup};
use crate::state::{
    CardSubstrate, MagicEventKind, ObjectRole, RelationEndpoint, RelationKind, RelationState,
};
use vizier_content_magic::{AbilityTrait, TargetPredicate};
use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorAttachmentTarget {
    Object(ObjectId),
    Player(PlayerId),
}
impl EditorAttachmentTarget {
    const fn endpoint(self) -> RelationEndpoint {
        match self {
            Self::Object(object) => RelationEndpoint::Object(object),
            Self::Player(player) => RelationEndpoint::Player(player),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorAttachment {
    pub current: Option<EditorAttachmentTarget>,
    /// None means inspect-only; an empty list still allows detaching.
    pub options: Option<Vec<EditorAttachmentTarget>>,
}

enum Kind<'a> {
    Aura(&'a TargetPredicate),
    Equipment,
}

fn source_kind(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Option<Kind<'_>>, PositionEditError> {
    let card = engine
        .state
        .active_object(object)
        .ok_or(PositionEditError::MissingObject)?;
    if !matches!(&card.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
        return Ok(None);
    }
    let current = engine
        .current_characteristics_shared(object)
        .map_err(|_| PositionEditError::InvalidPosition)?;
    let subtype = |name| {
        engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(name)
            .is_some_and(|id| current.type_line.subtypes.contains(&id))
    };
    if subtype("Aura") {
        let ability = engine.rules_query().aura_spell_ability(object).or_else(|| {
            let CardSubstrate::Token { definition, .. } =
                &card.representation.card_like()?.substrate
            else {
                return None;
            };
            engine
                .pack
                .catalog()
                .token(*definition)?
                .abilities
                .iter()
                .filter_map(|id| engine.pack.catalog().ability(*id))
                .find(|ability| ability.traits.contains(&AbilityTrait::AuraSpell))
        });
        return Ok(ability
            .and_then(|ability| ability.targets.first())
            .map(|target| Kind::Aura(&target.predicate)));
    }
    // Match the existing Equipment state-based owner. Other attachment kinds
    // need their own typed validator before they can advertise construction.
    if subtype("Equipment")
        && engine.card_definition(object).is_some_and(|definition| {
            engine
                .pack
                .abilities(definition)
                .iter()
                .any(|ability| ability.traits.contains(&AbilityTrait::Equip))
        })
    {
        return Ok(Some(Kind::Equipment));
    }
    Ok(None)
}

fn current(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Option<RelationState>, PositionEditError> {
    let mut relations = engine.state.active_relations().filter(|(_, relation)| {
        relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(object)
    });
    let first = relations.next().map(|(_, relation)| relation.clone());
    if relations.next().is_some() {
        return Err(PositionEditError::InvalidAttachment);
    }
    Ok(first)
}

fn legal(
    engine: &MagicEngine,
    object: ObjectId,
    kind: &Kind<'_>,
    target: EditorAttachmentTarget,
) -> Result<bool, PositionEditError> {
    if let EditorAttachmentTarget::Object(target) = target {
        if target == object {
            return Ok(false);
        }
        let Some(card) = engine.state.active_object(target) else {
            return Ok(false);
        };
        if matches!(&card.role, ObjectRole::Permanent(permanent) if permanent.phased_out) {
            return Ok(false);
        }
    }
    match kind {
        Kind::Aura(predicate) => crate::game::state_based::valid_aura_target(
            &engine.state,
            engine.query_environment(),
            object,
            predicate,
            target.endpoint(),
        )
        .map_err(|_| PositionEditError::InvalidPosition),
        Kind::Equipment => {
            let EditorAttachmentTarget::Object(target) = target else {
                return Ok(false);
            };
            if !engine
                .state
                .active_object(target)
                .is_some_and(|card| matches!(card.role, ObjectRole::Permanent(_)))
            {
                return Ok(false);
            }
            let equipment = engine
                .current_characteristics_shared(object)
                .map_err(|_| PositionEditError::InvalidPosition)?;
            let host = engine
                .current_characteristics_shared(target)
                .map_err(|_| PositionEditError::InvalidPosition)?;
            Ok(crate::game::equipment_attachment::legal_type_relationship(
                &engine.pack,
                &equipment.type_line,
                &host.type_line,
            ) && !crate::game::protection::protection_prevents_attachment(
                &engine.state,
                &engine.pack,
                &engine.characteristic_rules,
                target,
                object,
            )
            .map_err(|_| PositionEditError::InvalidPosition)?)
        }
    }
}

impl MagicEngine {
    /// Read exact attachment identity and game-owned setup candidates.
    ///
    /// # Errors
    /// Refuses missing objects, ambiguous relations or failed rules derivation.
    pub fn editor_attachment(
        &self,
        object: ObjectId,
    ) -> Result<EditorAttachment, PositionEditError> {
        let existing = current(self, object)?;
        let target = existing
            .as_ref()
            .map(|relation| match relation.to {
                RelationEndpoint::Object(object) => Ok(EditorAttachmentTarget::Object(object)),
                RelationEndpoint::Player(player) => Ok(EditorAttachmentTarget::Player(player)),
                RelationEndpoint::Component(_)
                | RelationEndpoint::Team(_)
                | RelationEndpoint::Region(_)
                | RelationEndpoint::Effect(_) => Err(PositionEditError::InvalidAttachment),
            })
            .transpose()?;
        let kind = source_kind(self, object)?;
        let options = match kind {
            Some(kind) => {
                let mut options = Vec::new();
                let candidates = self
                    .state
                    .active_objects()
                    .map(|(id, _)| EditorAttachmentTarget::Object(id))
                    .chain(
                        self.active_game()
                            .players
                            .keys()
                            .copied()
                            .map(EditorAttachmentTarget::Player),
                    );
                for candidate in candidates {
                    if legal(self, object, &kind, candidate)? {
                        options.push(candidate);
                    }
                }
                Some(options)
            }
            None => None,
        };
        Ok(EditorAttachment {
            current: target,
            options,
        })
    }
}

pub(super) fn apply(
    setup: &mut SemanticSetup,
    object: ObjectId,
    target: Option<EditorAttachmentTarget>,
) -> Result<(), PositionEditError> {
    let engine = setup.engine();
    let kind = source_kind(engine, object)?.ok_or(PositionEditError::UnsupportedObject)?;
    if let Some(target) = target
        && !legal(engine, object, &kind, target)?
    {
        return Err(PositionEditError::InvalidAttachment);
    }
    let old = current(engine, object)?;
    if old.as_ref().map(|relation| relation.to) == target.map(EditorAttachmentTarget::endpoint) {
        return Ok(());
    }
    if let Some(old) = old {
        setup
            .stage(vec![MagicEventKind::RelationRemoved {
                relation: old.id,
                before: old,
            }])
            .map_err(|_| PositionEditError::InvalidPosition)?;
    }
    let event = match target {
        Some(EditorAttachmentTarget::Object(target)) => {
            crate::game::aura_resolution::attachment_event(setup.engine(), object, target)
        }
        Some(EditorAttachmentTarget::Player(player)) => {
            crate::game::aura_resolution::player_attachment_event(setup.engine(), object, player)
        }
        None => return Ok(()),
    }
    .map_err(|_| PositionEditError::InvalidPosition)?;
    setup
        .stage(vec![event])
        .map_err(|_| PositionEditError::InvalidPosition)
}
