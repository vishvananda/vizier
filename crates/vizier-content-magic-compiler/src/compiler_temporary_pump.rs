use crate::{EffectRecipient, PermanentType};

pub(crate) fn opponents_creatures_selector() -> crate::ObjectSetSelector {
    crate::ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Creature],
        controller: Some(EffectRecipient::OpponentsOfAbilityController),
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}
