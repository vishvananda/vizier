//! The attached-token action retains its definition and destination in typed IR.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, ValueType};
#[path = "role_creation_render.rs"]
mod creation;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.resolution_payment.is_some()
        || ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::SpellCast)
    {
        return creation::render(catalog, face, ability);
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let element = super::role_composed_render::element_program(program);
    if program
        .parameters
        .first()
        .is_some_and(|parameter| parameter.value_type == ValueType::Ability)
        && !element.as_ref().is_some_and(|element| {
            ProgramDecoder::new(element).is_ok_and(|decoder| {
                decoder
                    .unique_action(ActionKind::CreateContinuousEffect)
                    .is_ok()
            })
        })
    {
        return creation::render(catalog, face, ability);
    }
    let program = element.as_ref().unwrap_or(program);
    let scalar;
    let program = if let [target] = ability.targets.as_slice()
        && target.minimum == 0
    {
        scalar = super::target_group_decode::scalar_program(program, target.maximum).ok_or(
            RulesTextErrorKind::InvalidProgramShape("optional Role target envelope"),
        )?;
        &scalar
    } else {
        program
    };
    render_scalar(catalog, face, ability, program)
}

pub(super) fn render_scalar(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &vizier_rules::Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(program)?;
    let inputs = decoder
        .unique_action(ActionKind::TokenCreationAttached)
        .or_else(|_| decoder.unique_action(ActionKind::ReflexiveAttachedCreation))?;
    let (inputs, reflexive) = if let [target, definition, controller, ordinal] = inputs {
        (
            &inputs[..3],
            Some((
                *target,
                *definition,
                *controller,
                decoder.integer(*ordinal)?,
            )),
        )
    } else {
        (inputs, None)
    };
    let [target, definition, controller] = inputs else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached token operands",
        ));
    };
    if target.value_type != ValueType::Target
        || definition.value_type != ValueType::Definition
        || controller.value_type != ValueType::Player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed attached token operands",
        ));
    }
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one attached token definition",
        ));
    };
    let token = catalog
        .token(*token_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached token definition",
        ))?;
    let mut output = TokenBuilder::default();
    let composed = super::role_composed_render::prefix(catalog, ability, &decoder, &mut output)?;
    if composed {
        decoder.require_validated_target(*target)?;
    } else if ability.kind == AbilityKind::Triggered {
        if ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.additional_events == [crate::TriggerEventKind::AttackersDeclared]
        }) {
            output.text("Whenever ");
            output.extend(super::fragments::source_subject(
                catalog, face, ability, false,
            ));
            output.text(" enters or attacks, create a ");
        } else {
            output.text(trigger_prefix(ability.trigger.as_deref().ok_or(
                RulesTextErrorKind::InvalidProgramShape("Role creation trigger"),
            )?)?);
        }
    } else {
        if ability.kind == AbilityKind::Activated {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        if program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    ..
                }
            )
        }) {
            output.text("Tap target creature. ");
        }
        decoder.require_validated_target(*target)?;
        output.text("Create a ");
    }
    output.token(RulesTextToken::LiteralCardName(token.name));
    output.text(" Role token attached to ");
    match ability.targets.as_slice() {
        [] if ability.kind == AbilityKind::Triggered => output.text("it"),
        [target] => {
            if composed
                || program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::SetObjectTapped,
                            ..
                        }
                    )
                })
            {
                output.text("it");
            } else {
                let mut target = target.clone();
                if target.minimum == 0 {
                    output.text("up to one ");
                }
                if let crate::TargetPredicate::PermanentCharacteristics { exclude_source, .. } =
                    &mut target.predicate
                    && *exclude_source
                {
                    output.text("another ");
                    *exclude_source = false;
                }
                output.text("target ");
                output.extend(target_phrase(catalog, &target)?);
            }
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached token destination",
            ));
        }
    }
    output.text(".");
    if let Some((_, _, _, ordinal)) = reflexive {
        let ordinal = u32::try_from(ordinal)
            .map_err(|_| RulesTextErrorKind::InvalidProgramShape("reflexive ordinal"))?;
        let followup = catalog
            .ability_on_owner(ability.owner, ordinal)
            .and_then(|id| catalog.ability(id))
            .ok_or(RulesTextErrorKind::MissingAbility)?;
        let [target] = followup.targets.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one reflexive fight target",
            ));
        };
        output.text(" When you do, that creature fights up to one target ");
        if matches!(
            target.predicate,
            crate::TargetPredicate::OpponentPermanentTypes(_)
        ) {
            output.text("creature you don't control");
        } else {
            output.extend(target_phrase(catalog, target)?);
        }
        output.text(".");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn trigger_prefix(trigger: &crate::TriggerDefinition) -> Result<&'static str, RulesTextErrorKind> {
    use crate::{AbilityZone, TriggerEventKind as Event, TriggerSubject};
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached-token trigger axes");
    match trigger.event {
        Event::ZoneChange if trigger.subject == TriggerSubject::Source => {
            match (trigger.from_zone, trigger.to_zone) {
                (Some(AbilityZone::Battlefield), Some(AbilityZone::Graveyard)) => {
                    Ok("When this creature dies, create a ")
                }
                (None, Some(AbilityZone::Battlefield)) => {
                    Ok("When this creature enters, create a ")
                }
                _ => Err(invalid()),
            }
        }
        Event::Reflexive if trigger.subject == TriggerSubject::Any => Ok("When you do, create a "),
        Event::ZoneChange
        | Event::Reflexive
        | Event::DayNightChanged
        | Event::FinishVoting
        | Event::EvidenceCollected
        | Event::LastCounterRemoved(_)
        | Event::CounterRemoved(_)
        | Event::CountersRemoved(_)
        | Event::AnyCountersRemoved
        | Event::CountersPlaced(_)
        | Event::AnyCountersPlaced
        | Event::CounterPlaced(_)
        | Event::MiracleRevealed
        | Event::RoomFullyUnlocked
        | Event::RoomDoorUnlocked
        | Event::BecomesMonstrous
        | Event::TurnsFaceUp
        | Event::Transforms
        | Event::PhasesIn
        | Event::PhasesOut
        | Event::Mutates
        | Event::Specializes
        | Event::AttractionVisited
        | Event::SpellCast
        | Event::AbilityActivated
        | Event::Damage
        | Event::StepOrPhase
        | Event::StateTrigger
        | Event::CombatBlock
        | Event::PermanentTapped
        | Event::LandPlayed
        | Event::AttackersDeclared
        | Event::AttackerUnblocked
        | Event::BecomesBlocking
        | Event::BecomesBlocked
        | Event::BecomesUntapped
        | Event::ControllerChanged
        | Event::LifeChange
        | Event::BecomesTarget
        | Event::BecomesPlotted
        | Event::ClassLevel(_)
        | Event::DrawCard
        | Event::EnlistedAsAttacker
        | Event::ExertedAsAttacker
        | Event::CreatureBlocks
        | Event::SpellCopied
        | Event::LifeGain
        | Event::SagaChapter(_)
        | Event::FinalChapterTriggered
        | Event::DungeonRoomEntered(_)
        | Event::PlayerAction(_)
        | Event::ObjectAct(_) => Err(invalid()),
    }
}
