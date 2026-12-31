//! A change of what activated abilities cost, over the shared object
//! predicate (rules 602.2b and 601.2f).
//!
//! The predicate reads the object whose ability is activated, and the payer
//! is the player who activates it. One evaluation visits each predicate atom
//! once: at most `MAXIMUM_PREDICATE_NODES` per candidate modifier.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityTrait, ActivationClass, ActivationSourceControl, ActivationSourceDisposition,
    ActivationTracking, BasicLandType, ColorSet, GrantedKeyword, RegionCardType, SpellCostPayer,
    SpellFilterWords, SubtypeId, Supertype,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ObjectPredicate, RegionKind, Register, ValueType};

use super::evaluator::{
    ChosenQuality, EvaluationError, PredicateInput, RuntimeQueries, StackTargets, predicate_holds,
};
use super::in_flight::InFlightSubject;
use super::query::RulesQuery;
use super::{AbilityActivation, MagicEngine};
use crate::state::{
    ObjectLocation, ObjectReference, ObjectRole, StackChoices, TargetRef, ZoneKind,
};

/// The operands of one modifier and the permanent it comes from.
pub(super) struct Filter<'a> {
    pub source: ObjectId,
    pub payer: SpellCostPayer,
    pub predicate: Option<&'a ObjectPredicate>,
    pub words: SpellFilterWords<'a>,
    /// The inputs after the words: the source of the rule and its controller.
    pub bound: &'a [Register],
    pub control: ActivationSourceControl,
    pub class: ActivationClass,
}

pub(super) fn matches(
    engine: &MagicEngine,
    subject: InFlightSubject,
    activation: AbilityActivation,
    targeting: Option<&StackChoices>,
    filter: &Filter<'_>,
) -> bool {
    // Before announcement only the priority holder can begin an activation.
    // Once announced, keep its actual actor.
    let actor = engine
        .in_flight
        .as_ref()
        .filter(|action| action.subject == subject)
        .map(|action| action.meta.player)
        .or_else(|| engine.priority_holder());
    let Some(actor) = actor else {
        return false;
    };
    let Some(controller) = engine.controller(filter.source) else {
        return false;
    };
    let pays = match filter.payer {
        SpellCostPayer::Any => true,
        SpellCostPayer::SourceController => actor == controller,
        SpellCostPayer::Opponent => opponents(engine, controller, actor),
        SpellCostPayer::Nonactive => engine.active_player() != Some(actor),
        SpellCostPayer::SourceAttachedPlayer => {
            engine.rules_query().attached_player(filter.source) == Some(actor)
        }
    };
    if !pays || !class_holds(engine, activation, filter.class) {
        return false;
    }
    // A description of an object without a zone names a permanent (rule
    // 109.2).
    if (filter.predicate.is_some() || filter.control != ActivationSourceControl::Any)
        && filter.control != ActivationSourceControl::YourGraveyard
        && !(filter.control == ActivationSourceControl::Any
            && filter.predicate.is_some_and(super::prohibition::names_any_zone))
        && !engine.state.objects().get(activation.source).is_some_and(
            |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
        )
    {
        return false;
    }
    let matches_control = match filter.control {
        ActivationSourceControl::Any => true,
        ActivationSourceControl::YourGraveyard => engine
            .state
            .active_object(activation.source)
            .is_some_and(|row| {
                row.location == engine.location(ZoneKind::Graveyard, Some(controller))
            }),
        ActivationSourceControl::You => engine.controller(activation.source) == Some(controller),
        ActivationSourceControl::Opponent => engine
            .controller(activation.source)
            .is_some_and(|other| opponents(engine, controller, other)),
    };
    if !matches_control {
        return false;
    }
    let Some(predicate) = filter.predicate else {
        return true;
    };
    // Color words of the source can be changed (rule 612.2).
    let Ok(source) = engine.current_characteristics_shared(filter.source) else {
        return false;
    };
    // The inputs after the words are the source and the controller, as the
    // filter reads them.
    let source_object = ObjectReference::Live(filter.source);
    let mut inputs = filter
        .words
        .iter()
        .map(PredicateInput::SubtypeName)
        .collect::<Vec<_>>();
    for bound in filter.bound {
        if bound.value_type == ValueType::Player {
            inputs.push(PredicateInput::Player(controller));
        } else {
            inputs.push(PredicateInput::Object(&source_object));
        }
    }
    let query = engine.rules_query();
    let targets = targeting.map(|choices| super::cast_record::stack_targets(query, choices));
    let view = ActivationQuery { query, targets };
    predicate_holds(
        &view,
        &ObjectReference::Live(activation.source),
        predicate,
        &inputs,
        &source.text_substitutions,
    )
    .unwrap_or(false)
}

/// Reads the activated source's permanent facts and the activation's announced
/// permanent targets (rules 602.2b and 601.2f).
struct ActivationQuery<'a> {
    query: RulesQuery<'a>,
    targets: Option<StackTargets>,
}

impl RuntimeQueries for ActivationQuery<'_> {
    fn player_graveyard_card_count(&self, player: PlayerId) -> Option<i64> {
        self.query.player_graveyard_card_count(player)
    }

    fn object_stack_targets(&self, _: &ObjectReference) -> Option<StackTargets> {
        self.targets.clone()
    }

    fn related_queries(&self) -> Option<&dyn RuntimeQueries> {
        Some(&self.query)
    }

    fn object_has_any_region_card_type(
        &self,
        object: &ObjectReference,
        types: &[RegionCardType],
    ) -> Option<bool> {
        self.query.object_has_any_region_card_type(object, types)
    }

    fn object_has_subtype_id(&self, object: &ObjectReference, subtype: SubtypeId) -> Option<bool> {
        self.query.object_has_subtype_id(object, subtype)
    }

    fn object_has_subtype(&self, object: &ObjectReference, subtype: &str) -> Option<bool> {
        RuntimeQueries::object_has_subtype(&self.query, object, subtype)
    }

    fn object_has_supertype(&self, object: &ObjectReference, supertype: Supertype) -> Option<bool> {
        self.query.object_has_supertype(object, supertype)
    }

    fn object_has_any_colors(&self, object: &ObjectReference, colors: ColorSet) -> Option<bool> {
        self.query.object_has_any_colors(object, colors)
    }

    fn object_is_token(&self, object: &ObjectReference) -> Option<bool> {
        self.query.object_is_token(object)
    }

    fn object_is_tapped(&self, object: &ObjectReference) -> Option<bool> {
        self.query.object_is_tapped(object)
    }

    fn object_has_keyword(
        &self,
        object: &ObjectReference,
        keyword: GrantedKeyword,
    ) -> Option<bool> {
        RuntimeQueries::object_has_keyword(&self.query, object, keyword)
    }

    fn chosen_quality(
        &self,
        source: &ObjectReference,
        kind: vizier_content_magic::EntryValueKind,
    ) -> Result<Option<ChosenQuality>, EvaluationError> {
        self.query.chosen_quality(source, kind)
    }

    fn object_has_card_name(
        &self,
        object: &ObjectReference,
        name: vizier_content_magic::CardNameId,
    ) -> Option<bool> {
        RuntimeQueries::object_has_card_name(&self.query, object, name)
    }

    fn object_has_basic_land_type(
        &self,
        object: &ObjectReference,
        land: BasicLandType,
    ) -> Option<bool> {
        RuntimeQueries::object_has_basic_land_type(&self.query, object, land)
    }

    fn object_controller(&self, object: &ObjectReference) -> Option<PlayerId> {
        RuntimeQueries::object_controller(&self.query, object)
    }

    fn object_owner(&self, object: &ObjectReference) -> Option<PlayerId> {
        RuntimeQueries::object_owner(&self.query, object)
    }

    fn target_is_legal(&self, group: u32, target: &TargetRef) -> bool {
        RuntimeQueries::target_is_legal(&self.query, group, target)
    }

    fn target_owner(&self, target: &TargetRef) -> Option<PlayerId> {
        RuntimeQueries::target_owner(&self.query, target)
    }

    fn region(&self, kind: RegionKind, owner: Option<PlayerId>) -> Option<ObjectLocation> {
        RuntimeQueries::region(&self.query, kind, owner)
    }

    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        RuntimeQueries::players_in_turn_order(&self.query)
    }
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        RuntimeQueries::players_of_the_game(&self.query)
    }

    fn object_mana_value(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_mana_value(&self.query, object)
    }

    fn object_toughness(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_toughness(&self.query, object)
    }

    fn object_base_power_toughness(&self, object: &ObjectReference) -> Option<(i64, i64)> {
        RuntimeQueries::object_base_power_toughness(&self.query, object)
    }

    fn object_chosen_basic_land_type(&self, object: &ObjectReference) -> Option<i64> {
        RuntimeQueries::object_chosen_basic_land_type(&self.query, object)
    }

    fn object_characteristic_count(&self, object: &ObjectReference, kind: i64) -> Option<i64> {
        RuntimeQueries::object_characteristic_count(&self.query, object, kind)
    }

    fn player_life_total(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::player_life_total(&self.query, player)
    }

    fn controlled_basic_land_count(&self, player: PlayerId, kind: BasicLandType) -> Option<i64> {
        RuntimeQueries::controlled_basic_land_count(&self.query, player, kind)
    }

    fn player_damage_this_turn(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::player_damage_this_turn(&self.query, player)
    }

    fn object_counter_count(&self, target: &TargetRef, kind: i64) -> Option<i64> {
        RuntimeQueries::object_counter_count(&self.query, target, kind)
    }

    fn creatures_died_this_turn(&self) -> Option<i64> {
        RuntimeQueries::creatures_died_this_turn(&self.query)
    }

    fn target_controller(&self, target: &TargetRef) -> Option<PlayerId> {
        RuntimeQueries::target_controller(&self.query, target)
    }

    fn target_power(&self, target: &TargetRef) -> Option<i64> {
        RuntimeQueries::target_power(&self.query, target)
    }
}

fn opponents(engine: &MagicEngine, one: PlayerId, other: PlayerId) -> bool {
    engine.rules_query().players_are_opponents(one, other)
}

/// The class of a special action that the engine pays as an activation:
/// an unlock of a Room door or a plot (rules 116.2, 702.170a and 709.5e). No
/// such action activates an ability.
pub(super) fn special_action(
    engine: &MagicEngine,
    action: AbilityActivation,
) -> Option<ActivationClass> {
    if super::plot::is_plot_action(engine, action) {
        return Some(ActivationClass::Plot);
    }
    let ability =
        engine.effective_activated_ability_definition(action.source, action.ability_ordinal)?;
    super::room::unlock_selection(engine.pack.catalog(), ability.id)
        .map(|_| ActivationClass::Unlock)
}

pub(super) fn class_holds(
    engine: &MagicEngine,
    action: AbilityActivation,
    class: ActivationClass,
) -> bool {
    let Some(ability) =
        engine.effective_activated_ability_definition(action.source, action.ability_ordinal)
    else {
        return false;
    };
    let Some(activation) = ability.activation.as_ref() else {
        return false;
    };
    let special = special_action(engine, action);
    if special.is_some() && special != Some(class) {
        return false;
    }
    match class {
        ActivationClass::Any => true,
        ActivationClass::Nonmana => !activation.is_mana_ability,
        ActivationClass::Equip => ability.traits.contains(&AbilityTrait::Equip),
        ActivationClass::Cycling => {
            activation.source_disposition == ActivationSourceDisposition::Cycle
        }
        ActivationClass::Boast => vizier_content_magic::is_boast_activation(activation),
        ActivationClass::Exhaust => activation.tracking == ActivationTracking::Exhaust,
        ActivationClass::PowerUp => activation.tracking == ActivationTracking::PowerUp,
        ActivationClass::Loyalty => activation.loyalty_cost.is_some(),
        ActivationClass::Ninjutsu => super::ninjutsu::is_ability(ability),
        ActivationClass::Unlock => special == Some(ActivationClass::Unlock),
        // "From your hand": a plot from another zone is not this cost.
        ActivationClass::Plot => {
            special == Some(ActivationClass::Plot)
                && engine.owner(action.source).is_some_and(|owner| {
                    engine.object_in_player_region(
                        action.source,
                        crate::state::ZoneKind::Hand,
                        owner,
                    )
                })
        }
    }
}
