use crate::ability_spec::step_trigger_ast;
use crate::{
    AbilityAst, EffectSpec, ObjectSetExtremum, ObjectSetSelector, PermanentType,
    SourceTapCondition, TriggerControllerScope, TriggerStep,
};

pub(crate) fn upkeep_least_power_destruction() -> AbilityAst {
    step_trigger_ast(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
        EffectSpec::ChooseAndDestroyOneObject {
            selector: ObjectSetSelector {
                color: None,
                color_negated: false,
                region: vizier_rules::RegionKind::Battlefield,
                region_owner: None,
                permanent_types: vec![PermanentType::Creature],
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
            },
            extremum: Some(ObjectSetExtremum::LeastPower),
            regeneration_allowed: false,
            optional: false,
        },
    )
}
