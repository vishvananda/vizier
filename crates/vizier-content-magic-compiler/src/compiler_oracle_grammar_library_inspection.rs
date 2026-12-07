//! Private library inspection, scoped result bindings and ordered follow-up.

use oracle_ir_grammar::model::ir;
use vizier_rules::RegionKind;

use crate::{
    AbilityAst, EffectPlayer, EffectSpec, LibraryTopAction, TargetSpecPredicate,
    ZoneMoveDestination, ZoneMovePlacement,
    ability_spec::{TargetSpec, activated_effects, one, spell_effects},
};

use super::{
    Lowered, activation, base_activation_limits, single_announced_target, single_operation,
    unannounced,
};

use ir::{
    Expr::Constant, Instruction, ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef,
    PlayerSet,
};

#[path = "compiler_oracle_grammar_bound_inspection.rs"]
pub(super) mod bound;

#[path = "compiler_oracle_grammar_exile_play.rs"]
mod exile_play;
#[path = "compiler_oracle_grammar_inspected_hand.rs"]
mod inspected_hand;
pub(super) use exile_play::conditional_exile_play;
#[path = "compiler_oracle_grammar_inspected_placement.rs"]
mod placement;
#[path = "compiler_oracle_grammar_private_inspection.rs"]
pub(super) mod private_inspection;
pub(super) use inspected_hand::trigger as inspected_hand_trigger;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Library {
    Controller,
    Target,
}

fn library(player: &PlayerRef) -> Option<Library> {
    match player {
        PlayerRef::AbilityController => Some(Library::Controller),
        PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        } => Some(Library::Target),
        _ => None,
    }
}

pub(super) fn controller_top_count(objects: &ObjectSet) -> Option<i64> {
    let (owner, count) = top(objects)?;
    (owner == Library::Controller).then_some(count)
}

fn top(objects: &ObjectSet) -> Option<(Library, i64)> {
    let ObjectSet::Take {
        objects,
        count: Constant(count),
        from: ir::SequenceEnd::Top,
    } = objects
    else {
        return None;
    };
    let ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: PlayerSet::One(player),
                zone: ir::EventZone::Library,
            },
        kind: ir::ObjectKind::Card,
        filter: ObjectFilter::Any,
    } = objects.as_ref()
    else {
        return None;
    };
    Some((library(player)?, *count))
}

fn look(instruction: &Instruction) -> Option<(Library, i64, &ir::ResultId)> {
    let Instruction::Effect {
        operation:
            Operation::LookAt {
                player: PlayerRef::AbilityController,
                objects,
            },
        result,
    } = instruction
    else {
        return None;
    };
    let (library, count) = top(objects)?;
    Some((library, count, result))
}

fn reorder_set(instruction: &Instruction, owner: Library) -> Option<&ObjectSet> {
    let Instruction::Effect {
        operation:
            Operation::ReorderLibrary {
                chooser: PlayerRef::AbilityController,
                library_owner,
                objects,
                end: ir::SequenceEnd::Top,
                order: ir::CardOrder::Chosen,
            },
        ..
    } = instruction
    else {
        return None;
    };
    (library(library_owner) == Some(owner)).then_some(objects)
}

fn observed_subset(objects: &ObjectSet, observation: &ir::ResultId) -> bool {
    matches!(objects, ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Library,
    } if matches!(objects.as_ref(), ObjectSet::Observed(result) if result.0 == observation.0))
}

fn any_player(announcement: &ir::Announcement) -> bool {
    single_announced_target(announcement).is_some_and(|spec| {
        matches!(
            (&spec.kind, &spec.filter, &spec.players),
            (
                ir::TargetKind::Player,
                ObjectFilter::Any,
                Some(PlayerSet::All)
            )
        )
    })
}

fn optional_target_shuffle(instruction: &Instruction) -> bool {
    let Instruction::Optional {
        decider: PlayerRef::AbilityController,
        body,
    } = instruction
    else {
        return false;
    };
    matches!(
        single_operation(body),
        Some(Operation::Shuffle {
            players: PlayerSet::One(PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }),
            excluding: None,
        })
    )
}

fn fixed_top_reorder(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<(Vec<TargetSpec>, EffectSpec)> {
    let [inspect, reorder] = body.instructions.as_slice() else {
        return None;
    };
    let (owner, count, observed) = look(inspect)?;
    let targets = match owner {
        Library::Controller if unannounced(announcement) => Vec::new(),
        Library::Target if any_player(announcement) => vec![one(TargetSpecPredicate::Player)],
        _ => return None,
    };
    let count = u16::try_from(count).ok()?;
    ((1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&count)
        && observed_subset(reorder_set(reorder, owner)?, observed))
    .then_some((
        targets,
        EffectSpec::ReorderRegionTop {
            count,
            destination: None,
        },
    ))
}

pub(super) fn source_entry_reorder(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !super::is_source_entry(event) {
        return None;
    }
    let (reorder_targets, effect) = fixed_top_reorder(announcement, body)?;
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]);
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    *targets = reorder_targets;
    Some((
        ast,
        "trigger.source_entry_library_reorder",
        "zone.library_top_reorder",
    ))
}

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    if let Some(lowered) = private_inspection::spell(announcement, body)
        .or_else(|| bound::spell(announcement, body))
        .or_else(|| inspected_hand::spell(announcement, body))
    {
        return Some(lowered);
    }
    if let Some(paid) = freerunning_top_receipt::freerunning_top(announcement, body) {
        return Some((
            spell_effects(
                Vec::new(),
                vec![EffectSpec::LibraryTop(
                    LibraryTopAction::ExileForPlayIfFreerunning {
                        ordinary_count: paid.ordinary_count,
                    },
                )],
                None,
            ),
            "spell.exile_top_for_play",
            "zone.exile_top_card_for_play",
        ));
    }
    if let Some((targets, effect)) = fixed_top_reorder(announcement, body) {
        return Some((
            spell_effects(targets, vec![effect], None),
            "spell.library_top_reorder",
            "zone.library_top_reorder",
        ));
    }
    if unannounced(announcement)
        && let Some(count) = immediate_exile_play(body)
    {
        return Some((
            spell_effects(
                Vec::new(),
                vec![EffectSpec::LibraryTop(
                    LibraryTopAction::ExileAndPlayDuringResolution { count },
                )],
                None,
            ),
            "spell.exile_top_and_play_during_resolution",
            "zone.exile_top_cards_for_play",
        ));
    }
    if unannounced(announcement)
        && let [movement, permission] = body.instructions.as_slice()
        && let Some(action @ LibraryTopAction::ExileForPlay { .. }) =
            exile_play::exile_play(movement, permission)
    {
        return Some((
            spell_effects(Vec::new(), vec![EffectSpec::LibraryTop(action)], None),
            "spell.exile_top_for_play",
            "zone.exile_top_card_for_play",
        ));
    }
    let (inspect, remaining) = body.instructions.split_first()?;
    let (owner, count, observed) = look(inspect)?;
    if owner == Library::Controller
        && unannounced(announcement)
        && let [select, bury] = remaining
        && let Some(lowered) = cloak_inspected_library_top(count, observed, select, bury)
    {
        return Some(lowered);
    }
    match (owner, count, remaining) {
        (Library::Target, 3, [reorder, shuffle])
            if any_player(announcement)
                && observed_subset(reorder_set(reorder, owner)?, observed)
                && optional_target_shuffle(shuffle) =>
        {
            Some((
                spell_effects(
                    vec![one(TargetSpecPredicate::Player)],
                    vec![
                        EffectSpec::ReorderRegionTop {
                            count: 3,
                            destination: None,
                        },
                        EffectSpec::MayShuffleTargetLibrary,
                    ],
                    None,
                ),
                "spell.look_top_three_reorder_may_shuffle",
                "zone.library_top_reorder_optional_shuffle",
            ))
        }
        (Library::Target, 5, [shuffle])
            if any_player(announcement) && optional_target_shuffle(shuffle) =>
        {
            Some((
                spell_effects(
                    vec![one(TargetSpecPredicate::Player)],
                    vec![
                        EffectSpec::Inspect(crate::InspectionSubject::LibraryTop {
                            owner: crate::EffectPlayer::Target,
                            count: 5,
                        }),
                        EffectSpec::MayShuffleTargetLibrary,
                    ],
                    None,
                ),
                "spell.look_top_cards_may_shuffle",
                "zone.library_top_look_may_shuffle",
            ))
        }
        (Library::Controller, 5, [choose, take, reorder])
            if unannounced(announcement)
                && choose_one_to_hand(observed, choose, take, reorder_set(reorder, owner)?) =>
        {
            Some((
                spell_effects(
                    Vec::new(),
                    vec![EffectSpec::ReorderRegionTop {
                        count: 5,
                        destination: Some(ZoneMoveDestination::PlayerRegion {
                            region: RegionKind::Hand,
                            player: EffectPlayer::AbilityController,
                            placement: ZoneMovePlacement::Top,
                        }),
                    }],
                    None,
                ),
                "spell.look_top_five_choose_one_reorder",
                "zone.library_top_choose_one_reorder",
            ))
        }
        (Library::Controller, 1..=32, [choose, exile, plot, take_rest])
            if unannounced(announcement)
                && plot_nonland(observed, choose, exile, plot, take_rest) =>
        {
            Some(crate::compiler_plot::plot_nonland_rest_to_hand(
                u16::try_from(count).ok()?,
            ))
        }
        _ => None,
    }
}

fn immediate_exile_play(body: &ir::Program) -> Option<u16> {
    use ir::{EventZone::Exile, PlayerRef::AbilityController};
    let [
        Instruction::Effect {
            result: moved,
            operation:
                Operation::Move {
                    objects,
                    destination,
                    qualifiers,
                },
        },
        Instruction::Effect {
            operation:
                Operation::PlayCards {
                    actor: PlayerSet::One(AbilityController),
                    action: ir::CardPlayAction::Either,
                    cards:
                        ObjectSet::InZone {
                            objects: arrivals,
                            zone: Exile,
                        },
                    count: ir::Count::AnyNumber,
                    terms,
                    group: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (Library::Controller, count) = top(objects)? else {
        return None;
    };
    if !face_up_exile(destination)
        || !qualifiers.is_empty()
        || !matches!(
            super::player_access::plain_play_cost(terms),
            Some(ir::PlayCost::Normal)
        )
        || !matches!(arrivals.as_ref(), ObjectSet::Transition {
            result, phase: ir::ObjectPhase::After
        } if result.0 == moved.0)
    {
        return None;
    }
    let count = u16::try_from(count).ok()?;
    (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .contains(&count)
        .then_some(count)
}

fn plot_nonland(
    observed: &ir::ResultId,
    choose: &Instruction,
    exile: &Instruction,
    plot: &Instruction,
    take_rest: &Instruction,
) -> bool {
    use ir::{EffectSubject, MovementDestination, ObjectPhase, Operand, SelectionConstraint};
    use oracle_ir_grammar::model::mtg_types::CardType;
    let Instruction::Effect {
        operation:
            Operation::ChooseObjects {
                player: PlayerRef::AbilityController,
                objects:
                    ObjectSet::Matching {
                        objects,
                        filter: ObjectFilter::Not(filter),
                    },
                count: ir::Count::UpTo(Constant(1)),
                constraints,
            },
        result: picked,
    } = choose
    else {
        return false;
    };
    let Instruction::Effect {
        operation:
            Operation::Move {
                objects: ObjectSet::Selected(selection),
                destination,
                qualifiers,
            },
        result: moved,
    } = exile
    else {
        return false;
    };
    let Instruction::Effect {
        operation:
            Operation::EffectOn {
                subject:
                    EffectSubject::Objects(ObjectSet::One(ObjectRef::Result {
                        result,
                        phase: ObjectPhase::After,
                        index: 0,
                    })),
                effects,
                until: None,
            },
        ..
    } = plot
    else {
        return false;
    };
    let Instruction::Effect {
        operation:
            Operation::Move {
                objects:
                    ObjectSet::InZone {
                        objects: rest,
                        zone: ir::EventZone::Library,
                    },
                destination: MovementDestination::OwnersHand(arrival),
                qualifiers: rest_qualifiers,
            },
        ..
    } = take_rest
    else {
        return false;
    };
    matches!(filter.as_ref(), ObjectFilter::CardType(CardType::Land))
        && observed_subset(objects, observed)
        && matches!(constraints.as_slice(), [SelectionConstraint::CanMoveTo { destination }]
            if face_up_exile(destination))
        && selection.0 == picked.0
        && face_up_exile(destination)
        && qualifiers.is_empty()
        && result.0 == moved.0
        && matches!(effects.as_slice(), [Operand::Term { family, form, operands }]
            if family == "ExiledCardEffect" && form == "IsPlotted" && operands.is_empty())
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && rest_qualifiers.is_empty()
        && matches!(rest.as_ref(), ObjectSet::Difference { objects, excluding }
            if matches!(objects.as_ref(), ObjectSet::Observed(id) if id.0 == observed.0)
                && matches!(excluding.as_ref(), ObjectSet::Union(parts)
                    if matches!(parts.as_slice(), [ObjectSet::Transition { result, phase: ObjectPhase::Before }]
                        if result.0 == moved.0)))
}

fn choose_one_to_hand(
    observed: &ir::ResultId,
    choose: &Instruction,
    take: &Instruction,
    reorder: &ObjectSet,
) -> bool {
    let Instruction::Effect {
        operation:
            Operation::ChooseObjects {
                player: PlayerRef::AbilityController,
                objects,
                count: ir::Count::AsManyAsCan(Constant(1)),
                constraints,
            },
        result: selection,
    } = choose
    else {
        return false;
    };
    let [
        ir::SelectionConstraint::CanMoveTo {
            destination: ir::MovementDestination::OwnersHand(choice_arrival),
        },
    ] = constraints.as_slice()
    else {
        return false;
    };
    if !observed_subset(objects, observed)
        || !choice_arrival.counters.is_empty()
        || !choice_arrival.states.is_empty()
    {
        return false;
    }
    let Instruction::Effect {
        operation:
            Operation::Move {
                objects: ObjectSet::Selected(selected),
                destination: ir::MovementDestination::OwnersHand(arrival),
                qualifiers,
            },
        result: moved,
    } = take
    else {
        return false;
    };
    selected.0 == selection.0
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty()
        && matches!(reorder, ObjectSet::InZone { objects, zone: ir::EventZone::Library }
            if matches!(objects.as_ref(), ObjectSet::Difference { objects, excluding }
                if matches!(objects.as_ref(), ObjectSet::Observed(result) if result.0 == observed.0)
                    && matches!(excluding.as_ref(), ObjectSet::Union(parts)
                        if matches!(parts.as_slice(), [ObjectSet::Transition { result, phase: ir::ObjectPhase::Before }] if result.0 == moved.0))))
}

pub(super) fn draw_then_topdeck_counts(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<(u16, u16)> {
    use ir::{
        Count, EventZone, Expr::Constant, Instruction::Effect, ObjectFilter, ObjectKind, ObjectSet,
        Operation, PlayerRef::AbilityController, PlayerSet::One, ZoneScope,
    };
    if !unannounced(announcement) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Draw {
                    players: One(AbilityController),
                    amount: Constant(draw),
                },
            ..
        },
        Effect {
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Zone {
                            scope:
                                ZoneScope::Players {
                                    zone: EventZone::Hand,
                                    players: One(AbilityController),
                                },
                            kind: ObjectKind::Card,
                            filter: ObjectFilter::Any,
                        },
                    count: Count::AsManyAsCan(Constant(put)),
                    constraints,
                },
            result,
        },
        Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selection),
                    destination:
                        ir::MovementDestination::Library {
                            order: ir::MovementOrder::DestinationDefault,
                            position: ir::LibraryPosition::Top,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != selection.0
        || !constraints.is_empty()
        || !qualifiers.is_empty()
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
    {
        return None;
    }
    Some((
        super::spell_program::bounded_count(*draw)?,
        super::spell_program::bounded_count(*put)?,
    ))
}

pub(super) fn source_attack_placement(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Object {
                event: ir::ObjectEvent::Attacks,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            }
        )
    {
        return None;
    }
    let (first, remaining) = body.instructions.split_first()?;
    let (Library::Controller, 1, _) = look(first)? else {
        return None;
    };
    let action = placement::lower(remaining)?;
    if !matches!(
        action,
        LibraryTopAction::ChooseInspectedPlacement {
            fallback: vizier_content_magic::inspected_top_placement::Fallback::Keep,
            ..
        }
    ) {
        return None;
    }
    Some((
        crate::ability_spec::trigger_ast(
            crate::compiler_triggers::source_attack_draw::source_attack_trigger(),
            vec![EffectSpec::LibraryTop(action)],
        ),
        "trigger.source_attack_inspected_top_placement",
        "trigger.source_attack_inspected_top_placement",
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if let Some(lowered) = private_inspection::activated(cost, limits, announcement, body)
        .or_else(|| bound::activated(cost, limits, announcement, body))
        .or_else(|| inspected_hand::activated(cost, limits, announcement, body))
    {
        return Some(lowered);
    }
    (base_activation_limits(limits, false) && limits.modifiers.is_empty()).then_some(())?;
    if !matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Mana(_) | ir::CostPart::TapSymbol]
            | [ir::CostPart::Mana(_), ir::CostPart::TapSymbol]
    ) {
        return None;
    }
    if let Some((targets, effect)) = fixed_top_reorder(announcement, body) {
        let syntax = if !targets.is_empty()
            && matches!(effect, EffectSpec::ReorderRegionTop { count: 3, .. })
        {
            "activated.look_top_three_reorder"
        } else {
            "activated.library_top_reorder"
        };
        return Some((
            activated_effects(
                activation::fixed_activation(cost, limits)?,
                targets,
                vec![effect],
                None,
            ),
            syntax,
            "zone.library_top_reorder",
        ));
    }
    if any_player(announcement)
        && let Some(missed_damage) = compare_named_top_card(body)
    {
        return Some((
            crate::compiler_activated::card_name::compare_named_top_card(
                activation::fixed_activation(cost, limits)?,
                missed_damage,
            ),
            "activated.card_name_reveal_top_card",
            "card_flow.card_name_reveal_top_card",
        ));
    }
    if unannounced(announcement)
        && let Some(allowed_type) = draw_reveal_discard_unless(body)
    {
        return Some(
            crate::compiler_draw_observation::draw_reveal_discard_unless(
                activation::fixed_activation(cost, limits)?,
                allowed_type,
            ),
        );
    }
    let (first, remaining) = body.instructions.split_first()?;
    let (targets, effect, syntax, mechanic) = match look(first) {
        Some((Library::Controller, 1, _)) if unannounced(announcement) => {
            let action = placement::lower(remaining)?;
            if !matches!(
                action,
                LibraryTopAction::ChooseInspectedPlacement {
                    fallback: vizier_content_magic::inspected_top_placement::Fallback::MayBottom,
                    ..
                }
            ) {
                return None;
            }
            (
                Vec::new(),
                EffectSpec::LibraryTop(action),
                "activated.choose_inspected_top_placement",
                "zone.choose_inspected_top_placement",
            )
        }
        Some((Library::Controller, 8, observed)) if unannounced(announcement) => {
            let [exile, reorder] = remaining else {
                return None;
            };
            (random_exile(observed, exile)
                && observed_subset(reorder_set(reorder, Library::Controller)?, observed))
            .then_some(())?;
            (
                Vec::new(),
                EffectSpec::LibraryTop(LibraryTopAction::RandomExileAndReorder {
                    look: 8,
                    count: 4,
                }),
                "activated.random_exile_top_then_reorder",
                "zone.random_exile_top_then_reorder",
            )
        }
        None if unannounced(announcement) => {
            let [permission] = remaining else {
                return None;
            };
            let action @ LibraryTopAction::ExileForPlay { .. } =
                exile_play::exile_play(first, permission)?
            else {
                return None;
            };
            (
                Vec::new(),
                EffectSpec::LibraryTop(action),
                "activated.exile_top_card_for_play",
                "zone.exile_top_card_for_play",
            )
        }
        _ => return None,
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation: activation::fixed_activation(cost, limits)?,
            additional_costs: Vec::new(),
            targets,
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

fn compare_named_top_card(body: &ir::Program) -> Option<i64> {
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseValue {
                    choosers: PlayerSet::One(chooser),
                    kind: ir::ValueKind::CardName,
                    terms,
                },
            ..
        },
        Instruction::Effect {
            operation: Operation::Reveal { objects },
            result,
        },
        Instruction::If {
            condition: has_card,
            then,
            otherwise: empty_library,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if library(chooser) != Some(Library::Target)
        || !matches!(terms.count, ir::ChoiceCount::Exactly(Constant(1)))
        || terms.secret
        || terms.unchosen
        || terms.random
        || terms.ordered
        || !terms.except.is_empty()
        || !matches!(terms.options.as_slice(), [ir::Operand::Term { family, form, operands }]
            if family == "CardsInOracle" && form == "AnyOracleCard" && operands.is_empty())
        || top(objects) != Some((Library::Target, 1))
        || !empty_library.instructions.is_empty()
        || !matches!(nonempty_object_count(has_card)?, ObjectSet::Observed(id) if id.0 == result.0)
    {
        return None;
    }
    let [
        Instruction::If {
            condition: name_matches,
            then: matching,
            otherwise: nonmatching,
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(nonempty_object_count(name_matches)?, ObjectSet::Matching {
        objects, filter: ObjectFilter::Chosen(ir::ValueKind::CardName),
    } if matches!(objects.as_ref(), ObjectSet::Observed(id) if id.0 == result.0))
    {
        return None;
    }

    let [matching] = matching.instructions.as_slice() else {
        return None;
    };
    let [
        nonmatching,
        Instruction::Effect {
            operation:
                Operation::DealDamage {
                    source: ObjectRef::Source,
                    recipients: ir::Recipients::Players(PlayerSet::One(damaged)),
                    amount: Constant(amount),
                    preventable: true,
                    rider: None,
                    additional: additional_damage,
                },
            ..
        },
    ] = nonmatching.instructions.as_slice()
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    let ir::MovementDestination::OwnersHand(hand) = observed_move(matching, result)? else {
        return None;
    };
    let ir::MovementDestination::OwnersGraveyard(graveyard) = observed_move(nonmatching, result)?
    else {
        return None;
    };
    (library(damaged) == Some(Library::Target)
        && *amount >= 0
        && hand.counters.is_empty()
        && hand.states.is_empty()
        && graveyard.counters.is_empty()
        && graveyard.states.is_empty())
    .then_some(*amount)
}

fn nonempty_object_count(condition: &ir::Condition) -> Option<&ObjectSet> {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Constant(1),
            },
    } = condition
    else {
        return None;
    };
    Some(objects)
}

fn observed_move<'a>(
    instruction: &'a Instruction,
    observed: &ir::ResultId,
) -> Option<&'a ir::MovementDestination> {
    let Instruction::Effect {
        operation:
            Operation::Move {
                objects: ObjectSet::Observed(id),
                destination,
                qualifiers,
            },
        ..
    } = instruction
    else {
        return None;
    };
    (id.0 == observed.0 && qualifiers.is_empty()).then_some(destination)
}

fn draw_reveal_discard_unless(body: &ir::Program) -> Option<crate::PermanentType> {
    use ir::{Comparison, Condition, Expr, NumberTest, ObjectPhase};
    let [
        Instruction::Effect {
            result: draw,
            operation:
                Operation::Draw {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Constant(1),
                },
        },
        Instruction::Effect {
            operation: Operation::Reveal { objects: revealed },
            ..
        },
        Instruction::If {
            condition: Condition::Not(condition),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let Condition::Compare {
        left: Expr::CountObjects(counted),
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Constant(1),
            },
    } = condition.as_ref()
    else {
        return None;
    };
    let ObjectSet::Matching {
        objects: matching,
        filter: ObjectFilter::CardType(kind),
    } = counted.as_ref()
    else {
        return None;
    };
    let Operation::DiscardObjects { objects: discarded } = single_operation(then)? else {
        return None;
    };
    let is_draw = |objects: &ObjectSet| matches!(objects, ObjectSet::Transition { result, phase: ObjectPhase::After } if result.0 == draw.0);
    (otherwise.instructions.is_empty()
        && is_draw(revealed)
        && is_draw(matching)
        && is_draw(discarded))
    .then(|| super::target_move::permanent_type(kind))
    .flatten()
}

fn face_up_exile(destination: &ir::MovementDestination) -> bool {
    matches!(destination, ir::MovementDestination::Exile {
        arrival,
        visibility: ir::ExileVisibility::FaceUp,
    } if arrival.counters.is_empty() && arrival.states.is_empty())
}

fn cloak_inspected_library_top(
    look: i64,
    observed: &ir::ResultId,
    select: &Instruction,
    bury: &Instruction,
) -> Option<Lowered> {
    use ir::{Count, ManifestSource, SelectionChooser, SelectionStep};
    let Instruction::Effect {
        operation: Operation::WithSelections { steps, action },
        ..
    } = select
    else {
        return None;
    };
    let [
        SelectionStep {
            binding,
            chooser: SelectionChooser::Players(PlayerSet::One(PlayerRef::AbilityController)),
            objects: candidates,
            count: Count::AsManyAsCan(Constant(take)),
            constraints,
        },
    ] = steps.as_slice()
    else {
        return None;
    };
    let Operation::Manifest {
        actor: PlayerSet::One(PlayerRef::AbilityController),
        source: ManifestSource::Cards(ObjectSet::Prepared(selection)),
        cloak: true,
        entry,
    } = action.as_ref()
    else {
        return None;
    };
    let Instruction::Effect {
        operation:
            Operation::ReorderLibrary {
                chooser: PlayerRef::AbilityController,
                library_owner: PlayerRef::AbilityController,
                objects: remaining,
                end: ir::SequenceEnd::Bottom,
                order: ir::CardOrder::Random,
            },
        ..
    } = bury
    else {
        return None;
    };
    if selection.0 != binding.0
        || !constraints.is_empty()
        || !observed_subset(candidates, observed)
        || !observed_subset(remaining, observed)
        || entry.tapped
        || entry.controller.is_some()
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
        || !(1..=32).contains(&look)
        || !(1..=look).contains(take)
    {
        return None;
    }
    Some((
        crate::compiler_cloak::inspected_library_top(
            u16::try_from(look).ok()?,
            u16::try_from(*take).ok()?,
        ),
        "spell.cloak_inspected",
        "cloak",
    ))
}

fn random_exile(observed: &ir::ResultId, instruction: &Instruction) -> bool {
    let Instruction::Effect {
        operation: Operation::WithSelections { steps, action },
        ..
    } = instruction
    else {
        return false;
    };
    let [
        ir::SelectionStep {
            binding,
            chooser: ir::SelectionChooser::Chance,
            objects,
            count: ir::Count::Exactly(Constant(4)),
            constraints,
        },
    ] = steps.as_slice()
    else {
        return false;
    };
    constraints.is_empty()
        && observed_subset(objects, observed)
        && matches!(action.as_ref(), Operation::Move {
            objects: ObjectSet::Prepared(selection),
            destination,
            qualifiers,
        } if selection.0 == binding.0 && face_up_exile(destination) && qualifiers.is_empty())
}

#[path = "compiler_oracle_grammar_freerunning_top_receipt.rs"]
mod freerunning_top_receipt;
