//! Lower search episodes after binding each use of the selected cards.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SuperType},
};

use crate::{
    AbilityAst, AbilityZone, ActivationSpec, BoundedZoneCardTypes, EffectPlayer, PermanentType,
    TargetSpecPredicate, ZoneMoveDestination,
};

use super::{Lowered, is_source_entry, mechanics::land_label};

#[derive(Clone, Copy)]
enum Quality<'a> {
    Any,
    BasicLand,
    Creature,
    LandSubtype(&'a str),
}

struct Search<'a> {
    choice: &'a ir::SearchChoice,
    destination: &'a ir::MovementDestination,
    revealed: bool,
}

pub(super) fn targeted_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    targeted_library_exile(cost, limits, announcement, body)
        .or_else(|| target_hand_exchange(cost, limits, announcement, body))
}

pub(super) fn shuffle_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let owner = shuffle_player(super::single_operation(body)?)?;
    let (player, targets) = match owner {
        ir::PlayerRef::AbilityController if super::unannounced(announcement) => {
            (EffectPlayer::AbilityController, Vec::new())
        }
        target if is_targeted_player(target) => {
            let target = super::single_announced_target(announcement)?;
            if !matches!(target.kind, ir::TargetKind::Player)
                || !matches!(target.filter, ir::ObjectFilter::Any)
                || !matches!(target.players, None | Some(ir::PlayerSet::All))
            {
                return None;
            }
            (
                EffectPlayer::Target,
                vec![crate::ability_spec::one(TargetSpecPredicate::Player)],
            )
        }
        _ => return None,
    };
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets,
            mode_choice: None,
            effects: vec![crate::compiler_library_search::shuffle_library(player)],
            duration: None,
        },
        "activated.library_shuffle",
        "library.shuffle",
    ))
}

fn targeted_library_exile(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Count, Expr, MovementDestination, ObjectFilter, PlayerSet, TargetKind};
    let target = super::single_announced_target(announcement)?;
    if !matches!(target.kind, TargetKind::Player)
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(target.players, None | Some(PlayerSet::All))
    {
        return None;
    }
    let Search {
        choice:
            ir::SearchChoice {
                count: Count::AsManyAsCan(Expr::Constant(count)),
                filter: ObjectFilter::Any,
                constraints,
            },
        destination:
            MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        revealed: false,
    } = search_episode(&body.instructions, is_targeted_player)?
    else {
        return None;
    };
    if !constraints.is_empty() || !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let (activation, None) = super::activation::fixed_cost(cost, limits)? else {
        return None;
    };
    Some(crate::compiler_library_search::target_exile(
        activation,
        super::spell_program::bounded_count(*count)?,
    ))
}

fn target_hand_exchange(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Count, EventZone, Expr, Instruction::Effect, MovementDestination, ObjectFilter, ObjectKind,
        ObjectPhase, ObjectSet, Operation, PlayerRef, PlayerSet, TargetKind, ZoneScope,
    };
    let target = super::single_announced_target(announcement)?;
    if !matches!(target.kind, TargetKind::Player)
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Move {
                    objects:
                        ObjectSet::Zone {
                            scope:
                                ZoneScope::Players {
                                    zone: EventZone::Hand,
                                    players: PlayerSet::One(player),
                                },
                            kind: ObjectKind::Card,
                            filter: ObjectFilter::Any,
                        },
                    destination:
                        MovementDestination::Library {
                            position: ir::LibraryPosition::Top,
                            order: ir::MovementOrder::DestinationDefault,
                            arrival,
                        },
                    qualifiers,
                },
            result: moved,
        },
        search @ ..,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let Search {
        choice:
            ir::SearchChoice {
                count: Count::AsManyAsCan(Expr::CountObjects(receipt)),
                filter: ObjectFilter::Any,
                constraints,
            },
        destination: MovementDestination::OwnersHand(return_arrival),
        revealed: false,
    } = search_episode(search, is_targeted_player)?
    else {
        return None;
    };
    if !is_targeted_player(player)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
        || !constraints.is_empty()
        || !return_arrival.counters.is_empty()
        || !return_arrival.states.is_empty()
        || !matches!(receipt.as_ref(), ObjectSet::TransitionWhere {
            result,
            phase: ObjectPhase::After,
            from: Some(EventZone::Hand),
            to: Some(EventZone::Library),
        } if result.0 == moved.0)
    {
        return None;
    }
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some(crate::compiler_library_search::target_hand_exchange(
        activation,
        additional.into_iter().collect(),
    ))
}

pub(super) fn is_targeted_player(player: &ir::PlayerRef) -> bool {
    matches!(
        player,
        ir::PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    if super::unannounced(announcement)
        && let Some(lowered) = established_spell_search(body)
    {
        return Some(lowered);
    }
    selected_spell(announcement, body)
}

// Casting-form branches need the selected-card instruction inside the mode,
// rather than a legacy ability-level resolution choice.
pub(super) fn selected_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let targets = selection_targets(announcement)?;
    let effect = selected_library_effects(&body.instructions, false)?;
    Some((
        crate::ability_spec::spell_effects(targets, vec![effect], None),
        "spell.library_selection",
        "library.selected_effects",
    ))
}

fn selection_targets(announcement: &ir::Announcement) -> Option<Vec<crate::TargetSpec>> {
    if super::unannounced(announcement) {
        return Some(Vec::new());
    }
    let target = super::single_announced_target(announcement)?;
    let predicate = super::activation_targets::player_target(target)?;
    Some(vec![crate::ability_spec::one(predicate)])
}

fn established_spell_search(body: &ir::Program) -> Option<Lowered> {
    let Search {
        choice,
        destination,
        revealed,
    } = controller_search(body)?;
    if let ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } = destination
        && let ir::SearchChoice {
            count: ir::Count::AsManyAsCan(ir::Expr::Constant(count)),
            filter: ir::ObjectFilter::Any,
            constraints,
        } = choice
        && !revealed
        && constraints.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        return Some(crate::compiler_library_search::controller_exile(
            super::spell_program::bounded_count(*count)?,
        ));
    }
    let quality = search_quality(choice)?;
    match destination {
        ir::MovementDestination::OwnersHand(arrival)
            if arrival.states.is_empty() && arrival.counters.is_empty() =>
        {
            match (quality, revealed) {
                (Quality::Any, false) => {
                    Some(crate::compiler_library_search::unrestricted_to_hand())
                }
                (Quality::BasicLand | Quality::Creature, true) => search_to_hand(quality),
                _ => None,
            }
        }
        ir::MovementDestination::Battlefield {
            controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
            arrival,
        } if !revealed
            && arrival.controller.is_none()
            && arrival.counters.is_empty()
            && arrival.states.is_empty() =>
        {
            match (quality, arrival.tapped) {
                (Quality::BasicLand, true) => {
                    Some(crate::compiler_library_search::basic_land_spell(true, true))
                }
                (Quality::BasicLand, false) => Some((
                    crate::compiler_library_search::battlefield_search_ast(
                        vec![PermanentType::Land],
                        vec!["Basic".to_owned()],
                        Vec::new(),
                    ),
                    "library.search_controller_basic_land_to_battlefield",
                    "library.search_basic_land_to_battlefield",
                )),
                (Quality::LandSubtype(subtype), false) => Some((
                    crate::compiler_library_search::battlefield_search_ast(
                        Vec::new(),
                        Vec::new(),
                        vec![subtype.to_owned()],
                    ),
                    "library.search_controller_to_battlefield",
                    "library.search_subtype_to_battlefield",
                )),
                _ => None,
            }
        }
        _ => None,
    }
}

pub(super) fn bounded_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Count, EntryController, Expr, MovementDestination, PlayerRef};
    if !super::unannounced(announcement) {
        return None;
    }
    if let Some(lowered) = basic_land_activation(cost, limits, &body.instructions) {
        return Some(lowered);
    }
    let Search {
        choice,
        destination:
            MovementDestination::Battlefield {
                controller: EntryController::Player(PlayerRef::AbilityController),
                arrival,
            },
        revealed: false,
    } = controller_search(body)?
    else {
        return None;
    };
    if arrival.tapped
        || arrival.controller.is_some()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !choice.constraints.is_empty()
        || !matches!(choice.count, Count::UpTo(Expr::Constant(1)))
    {
        return None;
    }
    let (types, subtype, maximum) = bounded_recruitment_filter(&choice.filter)?;
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    crate::compiler_library_search::bounded_battlefield(
        activation,
        additional.into_iter().collect(),
        types,
        vec![subtype],
        maximum,
    )
}

pub(super) fn selected_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let targets = selection_targets(announcement)?;
    let effect = selected_library_effects(&body.instructions, false)?;
    if matches!(&effect, crate::EffectSpec::SelectedLibraryEffects { selection, steps, .. }
        if selection.maximum() > 1 && matches!(steps.last(), Some(crate::ability_spec::SelectedLibraryEffect::Place { .. })))
    {
        return None;
    }
    let uses_chosen_x = matches!(
        &effect,
        crate::EffectSpec::SelectedLibraryEffects {
            selection,
            ..
        } if selection.uses_chosen_x()
    );
    let (activation, additional) = if uses_chosen_x {
        (super::activation::chosen_x_activation(cost, limits)?, None)
    } else {
        super::activation::fixed_cost(cost, limits)?
    };
    if matches!(
        effect,
        crate::EffectSpec::SelectedLibraryEffects {
            selection: crate::ability_spec::LibrarySelection::ResolutionChoice(_),
            ..
        }
    ) && additional.as_ref().is_some_and(|cost| {
        !matches!(
            cost,
            crate::AdditionalCostSpec::PayLife(crate::NumberExpr::Constant(_))
        )
    }) {
        return None;
    }
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets,
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        "activated.library_selection",
        "library.selected_effects",
    ))
}

fn basic_land_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    let (search, remaining) = instructions.split_first()?;
    let (movement, following) = remaining.split_first()?;
    let (selected, choice) = basic_land_selection(search)?;
    let mut effects = vec![move_battlefield_selection(movement, selected, &choice)?];
    match following {
        [] => {}
        [shuffle]
            if matches!(
                library_shuffle(shuffle),
                Some(ir::PlayerRef::AbilityController)
            ) =>
        {
            effects.push(crate::compiler_library_search::shuffle_library(
                EffectPlayer::AbilityController,
            ));
        }
        _ => return None,
    }
    let (mut activation, additional) = super::activation::fixed_cost(cost, limits)?;
    activation.resolution_object_choice = Some(Box::new(choice));
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: Vec::new(),
            mode_choice: None,
            effects,
            duration: None,
        },
        "activated.basic_land_library_search",
        "library.activated_basic_land_to_battlefield",
    ))
}

fn basic_land_selection(
    instruction: &ir::Instruction,
) -> Option<(&ir::ResultId, crate::ResolutionObjectChoiceSpec)> {
    let (result, ir::PlayerRef::AbilityController, choice) = library_selection(instruction)? else {
        return None;
    };
    if !matches!(search_quality(choice), Some(Quality::BasicLand)) {
        return None;
    }
    let mut choice = crate::compiler_library_search::library_choice(
        vec![PermanentType::Land],
        vec!["Basic".to_owned()],
        Vec::new(),
    );
    choice.reveal = false;
    Some((result, choice))
}

fn move_battlefield_selection(
    instruction: &ir::Instruction,
    selection: &ir::ResultId,
    choice: &crate::ResolutionObjectChoiceSpec,
) -> Option<crate::EffectSpec> {
    let (
        selected,
        ir::MovementDestination::Battlefield {
            controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
            arrival,
        },
    ) = selected_movement(instruction)?
    else {
        return None;
    };
    if selected.0 != selection.0
        || arrival.controller.is_some()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    Some(crate::compiler_library_search::move_library_selection(
        choice,
        if arrival.tapped {
            ZoneMoveDestination::SourceControllerBattlefieldTapped
        } else {
            ZoneMoveDestination::SourceControllerBattlefield
        },
    ))
}

fn bounded_recruitment_filter(
    filter: &ir::ObjectFilter,
) -> Option<(BoundedZoneCardTypes, String, u32)> {
    use ir::ObjectFilter as Filter;
    let Filter::AllOf(parts) = filter else {
        return None;
    };
    if parts.len() != 3 {
        return None;
    }
    let (mut domain, mut subtype, mut maximum) = (None, None, None);
    for part in parts {
        match part {
            Filter::Subtype(kind) if subtype.is_none() => {
                subtype = Some(super::target_move::permanent_subtype(kind)?);
            }
            Filter::CardType(kind) if domain.is_none() => {
                domain = Some(BoundedZoneCardTypes::Specific(vec![
                    super::target_move::permanent_type(kind)?,
                ]));
            }
            Filter::AnyOf(types) if domain.is_none() && all_permanent_types(types) => {
                domain = Some(BoundedZoneCardTypes::Permanent);
            }
            Filter::Property {
                property: ir::Property::ManaValue,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::LessOrEqual,
                        value: ir::Expr::Constant(value),
                    },
            } if maximum.is_none() => maximum = Some(u32::try_from(*value).ok()?),
            _ => return None,
        }
    }
    Some((domain?, subtype?, maximum?))
}

pub(super) fn all_permanent_types(types: &[ir::ObjectFilter]) -> bool {
    use ir::ObjectFilter as Filter;
    types.len() == vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES.len()
        && vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES
            .iter()
            .all(|name| {
                types.iter().any(|filter| match filter {
                    Filter::CardType(CardType::Battle) => *name == "Battle",
                    Filter::CardType(kind) => super::target_move::permanent_type(kind)
                        .is_some_and(|kind| kind.oracle_name() == *name),
                    _ => false,
                })
            })
}

pub(super) fn typecycling(
    origin: &ir::ObjectFilter,
    body: &ir::Program,
    activation: ActivationSpec,
) -> Option<Lowered> {
    use crate::compiler_activated::typecycling;
    let Search {
        choice,
        destination: ir::MovementDestination::OwnersHand(arrival),
        revealed: true,
    } = controller_search(body)?
    else {
        return None;
    };
    if !arrival.states.is_empty()
        || !arrival.counters.is_empty()
        || !choice.constraints.is_empty()
        || !matches!(choice.count, ir::Count::UpTo(ir::Expr::Constant(1)))
    {
        return None;
    }
    let predicate = typecycling::predicate(typecycling_label(origin)?)?;
    if typecycling::predicate(typecycling_label(&choice.filter)?)? != predicate {
        return None;
    }
    Some(typecycling::search(activation, predicate))
}

fn typecycling_label(filter: &ir::ObjectFilter) -> Option<&'static str> {
    use ir::ObjectFilter as Filter;
    match filter {
        Filter::CardType(CardType::Artifact) => Some("Artifact"),
        Filter::CardType(CardType::Creature) => Some("Creature"),
        Filter::CardType(CardType::Enchantment) => Some("Enchantment"),
        Filter::CardType(CardType::Land) => Some("Land"),
        Filter::AllOf(filters) if basic_land(filters) => Some("Basic land"),
        Filter::Subtype(subtype) => {
            land_label(subtype).or_else(|| super::tokens::creature_subtype(subtype))
        }
        _ => None,
    }
}

pub(super) fn preserve_choice_presentation(lowered: Lowered, clause: Option<&str>) -> Lowered {
    let tapped = match lowered.2 {
        "library.search_basic_land_to_battlefield_staged_that_card" => true,
        "library.search_basic_land_to_battlefield" => false,
        _ => return lowered,
    };
    // Oracle IR combines both pronouns into the same selected-card reference.
    // The established “put it” form presents a bounded list decision.
    let expected = if tapped {
        " tapped, then shuffle."
    } else {
        ", then shuffle."
    };
    if clause
        .and_then(|clause| clause.split_once(", put "))
        .and_then(|(_, movement)| movement.split_once(" onto the battlefield"))
        == Some(("it", expected))
    {
        return crate::compiler_library_search::basic_land_spell(tapped, false);
    }
    lowered
}

pub(super) fn source_entry(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let (body, optional) = match body.instructions.as_slice() {
        [
            ir::Instruction::Optional {
                decider: ir::PlayerRef::AbilityController,
                body,
            },
        ] => (body, true),
        _ => (body, false),
    };
    if optional
        && let Some((AbilityAst::SpellEffects(search), _, "library.search_basic_land_to_hand")) =
            established_spell_search(body)
        && let Some(lowered) =
            crate::compiler_triggers::entry_search::optional_basic_land_to_hand(search)
    {
        return Some(lowered);
    }
    if let Some(effect) = selected_library_effects(&body.instructions, optional) {
        return Some((
            crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]),
            "trigger.source_entry_library_selection",
            "library.selected_effects",
        ));
    }
    None
}

#[path = "compiler_oracle_grammar_selected_library.rs"]
mod selected_library;
use selected_library::effect as selected_library_effects;
pub(super) use selected_library::{
    movement as selected_destination, region_card_type, runtime_supertype,
};

pub(super) fn attached_combat_search(
    event: &ir::EventSpec,
    body: &ir::Program,
    host: Option<super::aura::Host>,
) -> Option<Lowered> {
    if !host?.creature() || !super::optional_triggers::attached_combat_damage(event) {
        return None;
    }
    let search = controller_search(super::optional_triggers::controller_optional(body)?)?;
    let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
        arrival,
    } = search.destination
    else {
        return None;
    };
    (!search.revealed
        && matches!(search_quality(search.choice)?, Quality::BasicLand)
        && arrival.controller.is_none()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && arrival.tapped)
        .then(crate::compiler_triggers::aura_card_capabilities::attached_combat_damage_search)
}

pub(super) fn upkeep_land_search(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    body: &ir::Program,
) -> Option<Lowered> {
    fn land_owner(count: &Expr) -> Option<&PlayerRef> {
        let Expr::CountObjects(objects) = count else {
            return None;
        };
        let ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: Filter::AllOf(filters),
        } = objects.as_ref()
        else {
            return None;
        };
        match filters.as_slice() {
            [
                Filter::CardType(CardType::Land),
                Filter::ControlledBy(One(player)),
            ]
            | [
                Filter::ControlledBy(One(player)),
                Filter::CardType(CardType::Land),
            ] => Some(player),
            _ => None,
        }
    }

    use ir::{
        Condition, Count, EventSpec, Expr, Expr::Constant, ObjectFilter as Filter, ObjectSet,
        PlayerRef, PlayerRef::AbilityController, PlayerSet, PlayerSet::One,
    };
    if !matches!(
        event,
        EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: One(AbilityController)
        }
    ) {
        return None;
    }
    let Condition::ExistsPlayer {
        players: PlayerSet::OpponentsOf(AbilityController),
        binding,
        condition,
    } = condition
    else {
        return None;
    };
    let Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value,
            },
    } = condition.as_ref()
    else {
        return None;
    };
    if !matches!(land_owner(left)?, PlayerRef::Bound(player) if player.0 == binding.0)
        || !matches!(land_owner(value)?, AbilityController)
    {
        return None;
    }
    let search = controller_search(super::optional_triggers::controller_optional(body)?)?;
    let ir::MovementDestination::OwnersHand(arrival) = search.destination else {
        return None;
    };
    let (Count::UpTo(Constant(maximum)), Filter::AllOf(filters)) =
        (&search.choice.count, &search.choice.filter)
    else {
        return None;
    };
    let maximum = super::spell_program::bounded_count(*maximum)?;
    (search.revealed
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
        && search.choice.constraints.is_empty()
        && basic_land(filters))
    .then(|| crate::compiler_triggers::upkeep_search::upkeep_basic_land_search(maximum))
}

fn search_to_hand(quality: Quality<'_>) -> Option<Lowered> {
    let (card_type, required_supertypes, syntax, mechanic) = match quality {
        Quality::BasicLand => (
            PermanentType::Land,
            vec!["Basic".to_owned()],
            "library.search_controller_basic_land_to_hand",
            "library.search_basic_land_to_hand",
        ),
        Quality::Creature => (
            PermanentType::Creature,
            Vec::new(),
            "library.search_controller_creature_to_hand",
            "library.search_creature_to_hand",
        ),
        _ => return None,
    };
    let predicate = TargetSpecPredicate::ZoneCards {
        zone: AbilityZone::Library,
        card_types: vec![card_type],
        required_supertypes,
        required_subtypes: Vec::new(),
    };
    Some((
        crate::compiler_library_search::qualified_to_hand(predicate, false),
        syntax,
        mechanic,
    ))
}

fn controller_search(body: &ir::Program) -> Option<Search<'_>> {
    search_episode(&body.instructions, |player| {
        matches!(player, ir::PlayerRef::AbilityController)
    })
}

fn search_episode(
    instructions: &[ir::Instruction],
    matches_owner: impl Fn(&ir::PlayerRef) -> bool,
) -> Option<Search<'_>> {
    use ir::{Instruction::Effect, ObjectSet::Selected, Operation};

    let (search, rest) = instructions.split_first()?;
    let (shuffle, preceding) = rest.split_last()?;
    let (movement, between) = preceding.split_last()?;
    let (result, owner, choice) = library_selection(search)?;
    let (selected, destination) = selected_movement(movement)?;
    let shuffled = library_shuffle(shuffle)?;
    (result.0 == selected.0 && matches_owner(owner) && matches_owner(shuffled)).then_some(())?;
    let revealed = match between {
        [] => false,
        [
            Effect {
                operation:
                    Operation::Reveal {
                        objects: Selected(shown),
                    },
                ..
            },
        ] if shown.0 == result.0 => true,
        _ => return None,
    };
    Some(Search {
        choice,
        destination,
        revealed,
    })
}

fn library_selection(
    instruction: &ir::Instruction,
) -> Option<(&ir::ResultId, &ir::PlayerRef, &ir::SearchChoice)> {
    let (result, ir::PlayerRef::AbilityController, owner, choice) = search_selection(instruction)?
    else {
        return None;
    };
    Some((result, owner, choice))
}

fn search_selection(
    instruction: &ir::Instruction,
) -> Option<(
    &ir::ResultId,
    &ir::PlayerRef,
    &ir::PlayerRef,
    &ir::SearchChoice,
)> {
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::Search {
                searcher,
                library_owner,
                top: None,
                choices,
                also,
                either: false,
                outside: false,
            },
    } = instruction
    else {
        return None;
    };
    let [choice] = choices.as_slice() else {
        return None;
    };
    also.is_empty()
        .then_some((result, searcher, library_owner, choice))
}

fn selected_movement(
    instruction: &ir::Instruction,
) -> Option<(&ir::ResultId, &ir::MovementDestination)> {
    let ir::Instruction::Effect {
        operation:
            ir::Operation::Move {
                objects: ir::ObjectSet::Selected(selected),
                destination,
                qualifiers,
            },
        ..
    } = instruction
    else {
        return None;
    };
    qualifiers.is_empty().then_some((selected, destination))
}

fn library_shuffle(instruction: &ir::Instruction) -> Option<&ir::PlayerRef> {
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    shuffle_player(operation)
}

fn shuffle_player(operation: &ir::Operation) -> Option<&ir::PlayerRef> {
    let ir::Operation::Shuffle {
        players: ir::PlayerSet::One(player),
        excluding: None,
    } = operation
    else {
        return None;
    };
    Some(player)
}

fn search_quality(choice: &ir::SearchChoice) -> Option<Quality<'_>> {
    use ir::{Count, Expr::Constant, ObjectFilter as Filter};
    if !choice.constraints.is_empty() {
        return None;
    }
    Some(match (&choice.count, &choice.filter) {
        (Count::AsManyAsCan(Constant(1)), Filter::Any) => Quality::Any,
        (Count::UpTo(Constant(1)), Filter::CardType(CardType::Creature)) => Quality::Creature,
        (Count::UpTo(Constant(1)), Filter::Subtype(subtype)) => {
            Quality::LandSubtype(land_label(subtype)?)
        }
        (Count::UpTo(Constant(1)), Filter::AllOf(filters)) if basic_land(filters) => {
            Quality::BasicLand
        }
        _ => return None,
    })
}

fn basic_land(filters: &[ir::ObjectFilter]) -> bool {
    use ir::ObjectFilter as Filter;
    matches!(
        filters,
        [
            Filter::Supertype(SuperType::Basic),
            Filter::CardType(CardType::Land)
        ] | [
            Filter::CardType(CardType::Land),
            Filter::Supertype(SuperType::Basic)
        ]
    )
}
