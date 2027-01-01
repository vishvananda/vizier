//! Plan a bounded ordered-library choice from verified program effects.

use vizier_core::{ObjectId, PlayerId};

use super::super::evaluator::{CoreActionEffect, ProgramEffect};
use super::super::query::RulesQuery;
use super::{Choice, ChoiceMode, Schedule, placement};
use crate::state::{ObjectLocation, RegionScope, ZoneKind};

pub(in crate::game) fn handles(effects: &[ProgramEffect]) -> bool {
    if matches!(
        effects,
        [ProgramEffect::CoreAction(
            CoreActionEffect::ChooseInspectedLibraryTopPlacement { .. }
                | CoreActionEffect::InspectedLibraryCardToHand { .. }
        )]
    ) {
        return true;
    }
    let effects = without_schedule_tail(effects);
    let has_inspection = matches!(
        effects,
        [
            ProgramEffect::CoreAction(CoreActionEffect::InspectLibraryTop { .. }),
            ..
        ]
    );
    let effects = without_inspection_prefix(effects);
    matches!(
        effects,
        [ProgramEffect::CoreAction(CoreActionEffect::Hideaway {
            kind: vizier_rules::HideawayProcedureKind::Inspect,
            ..
        })]
    ) || matches!(
        effects,
        [
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                destination: None,
                ..
            }),
            ProgramEffect::CoreAction(CoreActionEffect::MayShuffleLibrary { .. })
        ]
    ) || matches!(
        effects,
        [ProgramEffect::CoreAction(
            CoreActionEffect::ReorderRegionTop { .. }
        )]
    ) || matches!(
        effects,
        [ProgramEffect::CoreAction(
            CoreActionEffect::ManifestFromInspectedLibraryTop { .. }
                | CoreActionEffect::CloakFromInspectedLibraryTop { .. }
                | CoreActionEffect::CloakFromHand { .. }
        )]
    ) || (has_inspection
        && matches!(
            effects,
            [ProgramEffect::CoreAction(
                CoreActionEffect::MayShuffleLibrary { .. }
            )]
        ))
}

fn without_inspection_prefix(effects: &[ProgramEffect]) -> &[ProgramEffect] {
    match effects {
        [
            ProgramEffect::CoreAction(CoreActionEffect::InspectLibraryTop { .. }),
            remaining @ ..,
        ] => remaining,
        _ => effects,
    }
}

fn without_schedule_tail(effects: &[ProgramEffect]) -> &[ProgramEffect] {
    match effects {
        [prefix @ .., ProgramEffect::ScheduleProgram { .. }] => prefix,
        _ => effects,
    }
}

fn schedule_from_effects(effects: &[ProgramEffect]) -> Option<Schedule> {
    let ProgramEffect::ScheduleProgram {
        second,
        ability,
        boundary,
        captures,
    } = effects.last()?
    else {
        return None;
    };
    Some(Schedule {
        payload: super::super::schedule::Payload {
            creator: *ability,
            second: *second,
        },
        boundary: *boundary,
        captures: captures.clone(),
    })
}

pub(super) fn choice_from_effects(
    engine: RulesQuery<'_>,
    effects: &[ProgramEffect],
    stack_object: ObjectId,
) -> Option<Choice> {
    let schedule = schedule_from_effects(effects);
    let effects = without_schedule_tail(effects);
    let (inspection, effects) = match effects {
        [
            ProgramEffect::CoreAction(CoreActionEffect::InspectLibraryTop {
                viewer,
                player,
                count,
            }),
            remaining @ ..,
        ] => (Some((*viewer, *player, *count)), remaining),
        _ => (None, effects),
    };
    if let [
        ProgramEffect::CoreAction(CoreActionEffect::ChooseInspectedLibraryTopPlacement {
            player,
            card_type,
            tapped,
            fallback,
        }),
    ] = effects
    {
        return (inspection.is_none() && schedule.is_none())
            .then(|| placement::choice(engine, *player, *card_type, *tapped, *fallback))
            .flatten();
    }
    let (controller, target, region, count, mode) =
        choose_mode(engine, effects, inspection, stack_object)?;
    if matches!(mode, ChoiceMode::InspectedHand { .. })
        && (inspection.is_some() || schedule.is_some())
    {
        return None;
    }

    if inspection.is_some_and(|inspection| inspection != (controller, target, count)) {
        return None;
    }
    let kind = if matches!(mode, ChoiceMode::CloakHand) {
        ZoneKind::Hand
    } else {
        ZoneKind::Library
    };
    if region != engine.location(kind, Some(target)) {
        return None;
    }
    let region_state = engine.active_game().regions.get(region.region)?;
    let top = region_state
        .loose_objects
        .iter()
        .rev()
        .take(usize::from(
            if matches!(
                mode,
                ChoiceMode::OrderAfterMove
                    | ChoiceMode::InspectedHand {
                        selected_moved: true,
                        ..
                    }
            ) {
                count.checked_sub(1)?
            } else {
                count
            },
        ))
        .copied()
        .collect();
    Some(Choice {
        controller,
        target,
        region: region.region,
        count,
        top,
        mode,
        schedule,
    })
}

fn choose_mode(
    engine: RulesQuery<'_>,
    effects: &[ProgramEffect],
    inspection: Option<(PlayerId, PlayerId, u16)>,
    stack_object: ObjectId,
) -> Option<(PlayerId, PlayerId, ObjectLocation, u16, ChoiceMode)> {
    Some(match effects {
        [
            ProgramEffect::CoreAction(CoreActionEffect::InspectedLibraryCardToHand {
                player,
                count,
                remainder,
            }),
        ] => {
            use vizier_content_magic::inspected_library_hand::Remainder;
            let remainder = match *remainder {
                Remainder::RandomBottom => Remainder::RandomBottom,
                Remainder::ChosenBottom => Remainder::ChosenBottom,
                Remainder::Graveyard(destination) => {
                    if destination != engine.location(ZoneKind::Graveyard, Some(*player)) {
                        return None;
                    }
                    Remainder::Graveyard(())
                }
            };
            let choice =
                super::inspected_hand::definition(engine, stack_object, (*count, remainder))?;
            (
                *player,
                *player,
                engine.location(ZoneKind::Library, Some(*player)),
                *count,
                ChoiceMode::InspectedHand {
                    remainder,
                    selected_moved: remainder.needs_order()
                        && engine.is_resolving_object(stack_object),
                    required: choice.minimum == 1,
                    reveal: choice.reveal,
                },
            )
        }
        [ProgramEffect::CoreAction(CoreActionEffect::CloakFromHand { player })] => (
            *player,
            *player,
            engine.location(ZoneKind::Hand, Some(*player)),
            u16::MAX,
            ChoiceMode::CloakHand,
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::CloakFromInspectedLibraryTop {
                player,
                look,
                take,
            }),
        ] => (
            *player,
            *player,
            engine.location(ZoneKind::Library, Some(*player)),
            *look,
            ChoiceMode::Cloak { take: *take },
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::Hideaway {
                player,
                kind: vizier_rules::HideawayProcedureKind::Inspect,
                count,
            }),
        ] => (
            *player,
            *player,
            engine.location(ZoneKind::Library, Some(*player)),
            *count,
            ChoiceMode::Hideaway,
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::ManifestFromInspectedLibraryTop { player }),
        ] => (
            *player,
            *player,
            engine.location(ZoneKind::Library, Some(*player)),
            2,
            ChoiceMode::ManifestFromInspectedLibraryTop,
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                player,
                region,
                count,
                destination: None,
            }),
        ] => {
            let target = match engine.active_game().regions.get(region.region)?.scope {
                RegionScope::Player(player) => player,
                RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(_) => return None,
            };
            (
                *player,
                target,
                *region,
                *count,
                ChoiceMode::Reorder { shuffle: false },
            )
        }
        [
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                player: controller,
                region,
                count,
                destination: None,
            }),
            ProgramEffect::CoreAction(CoreActionEffect::MayShuffleLibrary {
                player: shuffle_controller,
                library_owner: target,
            }),
        ] if controller == shuffle_controller
            && *region == engine.location(ZoneKind::Library, Some(*target)) =>
        {
            (
                *controller,
                *target,
                *region,
                *count,
                ChoiceMode::Reorder { shuffle: true },
            )
        }
        [
            ProgramEffect::CoreAction(CoreActionEffect::MayShuffleLibrary {
                player: controller,
                library_owner: target,
            }),
        ] if inspection.is_some_and(|(viewer, inspected, _)| {
            viewer == *controller && inspected == *target
        }) =>
        {
            (
                *controller,
                *target,
                engine.location(ZoneKind::Library, Some(*target)),
                inspection?.2,
                ChoiceMode::Inspect,
            )
        }
        [
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                player,
                region,
                count,
                destination: Some(destination),
            }),
        ] if *destination == *region => {
            let target = match engine.active_game().regions.get(region.region)?.scope {
                RegionScope::Player(player) => player,
                RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(_) => return None,
            };
            (*player, target, *region, *count, ChoiceMode::Scry)
        }
        [
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                player,
                region,
                count,
                destination: Some(destination),
            }),
        ] if *destination == engine.location(ZoneKind::Hand, Some(*player)) => (
            *player,
            *player,
            *region,
            *count,
            if engine.is_resolving_object(stack_object) {
                ChoiceMode::OrderAfterMove
            } else {
                ChoiceMode::MoveOne {
                    destination: *destination,
                }
            },
        ),
        [
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                player,
                region,
                count,
                destination: Some(destination),
            }),
        ] if *destination == engine.location(ZoneKind::Graveyard, Some(*player)) => (
            *player,
            *player,
            *region,
            *count,
            ChoiceMode::MoveAny {
                destination: *destination,
                marker: stack_object,
            },
        ),
        _ => return None,
    })
}
