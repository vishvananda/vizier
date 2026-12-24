

pub(crate) fn reattachment_land_selector() -> ObjectSetSelector {
    ObjectSetSelector {
        color: None,
        color_negated: false,
        region: RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Land],
        controller: None,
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
