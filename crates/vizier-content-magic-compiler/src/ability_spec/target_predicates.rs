use super::TargetSpecPredicate;
use crate::{
    AbilityZone, CreatureTarget, DestroyTargetSelector, MoveTargetSelector, PermanentType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetSpecControllerRelation {
    Any,
    SourceController,
    OpponentOfSourceController,
    ControllerControlsBasicLand(crate::BasicLandType),
    NotSourceController,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetSpecOwnerRelation {
    Any,
    SourceController,
    OpponentOfSourceController,
}

pub(crate) fn creature_target(target: CreatureTarget) -> TargetSpecPredicate {
    match target {
        CreatureTarget::Any => TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        CreatureTarget::Blocking => TargetSpecPredicate::BlockingCreature,
        CreatureTarget::Tapped => TargetSpecPredicate::TappedCreature,
    }
}

pub(crate) fn destroy_target(selector: &DestroyTargetSelector) -> TargetSpecPredicate {
    match selector {
        DestroyTargetSelector::Creature(target) => creature_target(*target),
        DestroyTargetSelector::PermanentTypes(types) => {
            TargetSpecPredicate::PermanentTypes(types.clone())
        }
        DestroyTargetSelector::PermanentColor(color) => TargetSpecPredicate::PermanentColor(*color),
        DestroyTargetSelector::PermanentSubtype(subtype) => {
            TargetSpecPredicate::PermanentSubtype(subtype.clone())
        }
        DestroyTargetSelector::PermanentCharacteristics {
            required_types,
            excluded_types,
            excluded_colors,
        } => TargetSpecPredicate::PermanentCharacteristics {
            required_types: required_types.clone(),
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: excluded_types.clone(),
            excluded_colors: excluded_colors.clone(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: super::TargetSpecControllerRelation::Any,
            owner: super::TargetSpecOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: false,
            comparisons: Vec::new(),
        },
    }
}

pub(crate) fn move_target(selector: &MoveTargetSelector) -> TargetSpecPredicate {
    match selector {
        MoveTargetSelector::BattlefieldPermanentTypes(types) => {
            TargetSpecPredicate::PermanentTypes(types.clone())
        }
        MoveTargetSelector::SourceControllerGraveyardCards { card_types } => {
            TargetSpecPredicate::SourceControllerZoneCards {
                zone: AbilityZone::Graveyard,
                card_types: card_types.clone(),
            }
        }
    }
}
