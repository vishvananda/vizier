use vizier_rules::RegionKind;

use crate::{
    AbilityAst, AbilityZone, EffectPlayer, EffectPrimitive, EffectSpec, LibrarySearchPlan,
    PermanentType, ResolutionObjectChoiceSpec, TargetSpecPredicate, TriggerPlayer,
    ZoneMoveDestination, ZoneMovePlacement,
};

pub(crate) fn upkeep_basic_land_search(maximum: u16) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    trigger.subject = crate::TriggerSubject::Source;
    trigger.intervening_condition = Some(crate::TriggerConditionSpec::OpponentControlsMoreLands);
    let choice = ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::ZoneCards {
            zone: AbilityZone::Library,
            card_types: vec![PermanentType::Land],
            required_supertypes: vec!["Basic".to_owned()],
            required_subtypes: Vec::new(),
        },
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 0,
        maximum,
        reveal: true,
    };
    let search = EffectSpec::Primitive(EffectPrimitive::SearchRegion {
        plan: LibrarySearchPlan::Selected {
            owner: EffectPlayer::AbilityController,
            choice: Box::new(choice),
        },
        destination: ZoneMoveDestination::PlayerRegion {
            region: RegionKind::Hand,
            player: EffectPlayer::AbilityController,
            placement: ZoneMovePlacement::Top,
        },
        optional: true,
    });
    (
        crate::ability_spec::trigger_ast(trigger, vec![search]),
        "trigger.upkeep_basic_land_hand_search",
        "library.upkeep_basic_land_search",
    )
}
