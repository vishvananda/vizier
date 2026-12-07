//! Capture-free delayed payloads compose with timing and optional cancellation.

use vizier_rules::{
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, ValueType,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, object_subject};
use super::misc_render::{TokenQuantity, append_token_body};
use super::schedule_payload::{linked_companion, plain_trigger, plain_trigger_with_subject};
use super::schedule_render::{append_boundary_subject, boundary_step_name};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, AbilitySource, AbilityZone, DefinitionCatalog,
    ManaSymbol, NumberExpr, StaticOperation, TargetPredicate, TriggerControllerScope,
    TriggerDefinition, TriggerEventKind, TriggerSubject, decode_static_operation,
};

#[derive(Clone, Copy)]
enum Payload {
    Token(i64),
    PlayerChange(ProposalKind, i64),
    Draw(i64),
}

/// Renders "Whenever a creature dealt damage by <source> this turn dies, put
/// that card onto the battlefield under your control at the beginning of the
/// next end step." plus the sacrifice clause the armed follow-up carries.
pub(super) fn render_reanimate_damaged_creature(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(invalid("damage-history death trigger"))?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::DamagedBySourceThisTurn
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.controller_scope != TriggerControllerScope::Any
    {
        return Err(invalid("creature damaged by source dies trigger"));
    }
    let primary = catalog
        .program(
            ability
                .programs
                .resolution
                .ok_or(invalid("scheduled primary"))?,
        )
        .ok_or(invalid("scheduled primary"))?;
    let boundary = ProgramDecoder::new(primary)?.captured_subject_scheduled_boundary()?;
    if boundary.step != vizier_rules::ScheduleStep::End {
        return Err(invalid("next end step schedule"));
    }
    let (payload, _) = linked_companion(catalog, ability, Some(boundary))
        .ok_or(invalid("linked scheduling metadata"))?;
    let payload_program = catalog
        .program(
            payload
                .programs
                .resolution
                .ok_or(invalid("scheduled payload"))?,
        )
        .ok_or(invalid("scheduled payload"))?;
    if !payload_program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )
    }) {
        return Err(invalid("scheduled reanimation move"));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever a creature dealt damage by ");
    output.extend(object_subject(catalog, face, false));
    output.text(
        " this turn dies, put that card onto the battlefield under your control at the beginning of the next end step.",
    );
    if armed_control_loss_sacrifice(catalog, payload, payload_program) {
        output.text(" Sacrifice the creature when you lose control of ");
        output.extend(object_subject(catalog, face, false));
        output.text(".");
    }
    Ok(output.finish())
}

/// Reports whether the payload arms a follow-up that sacrifices the moved card
/// once the source changes controller.
fn armed_control_loss_sacrifice(
    catalog: &DefinitionCatalog,
    payload: &AbilityDefinition,
    payload_program: &Program,
) -> bool {
    if !payload_program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                ..
            }
        )
    }) {
        return false;
    }
    catalog
        .linked_ability_with_role(payload.id, crate::DELAYED_FOLLOWUP_LINK_ROLE)
        .and_then(|armed| catalog.ability(armed))
        .and_then(|armed| armed.trigger.as_ref())
        .is_some_and(|trigger| trigger.event == TriggerEventKind::ControllerChanged)
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ability.targets.is_empty()
        || !ability.programs.continuous.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid("capture-free scheduled ability"));
    }
    let spell_schedule = ability.kind == AbilityKind::Spell && ability.trigger.is_none();
    let activation_schedule = ability.kind == AbilityKind::Activated && ability.trigger.is_none();
    if !spell_schedule && !activation_schedule && ability.trigger.is_none() {
        return Err(invalid("scheduled trigger"));
    }
    let primary = catalog
        .program(
            ability
                .programs
                .resolution
                .ok_or(invalid("scheduled primary"))?,
        )
        .ok_or(invalid("scheduled primary"))?;
    let decoder = ProgramDecoder::new(primary)?;
    let (boundary, cost) = match decoder.scheduled_cancellation() {
        Ok((boundary, cost)) => (boundary, Some(cost)),
        Err(_) => (decoder.scheduled_boundary()?, None),
    };
    let (linked, _) = linked_companion(catalog, ability, Some(boundary))
        .ok_or(invalid("linked scheduling metadata"))?;
    let payload = catalog
        .program(
            linked
                .programs
                .resolution
                .ok_or(invalid("scheduled payload"))?,
        )
        .and_then(decode_payload)
        .ok_or(invalid("complete capture-free payload"))?;
    if !linked.programs.continuous.is_empty() || !linked.targets.is_empty() {
        return Err(invalid("capture-free companion"));
    }
    let mut output = TokenBuilder::default();
    if let Some(trigger) = ability.trigger.as_ref() {
        append_trigger(&mut output, catalog, face, ability, trigger, cost.is_some())?;
        output.text(", ");
    } else if activation_schedule {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    } else if !spell_schedule {
        return Err(invalid("scheduled trigger"));
    }
    append_payload(
        &mut output,
        catalog,
        face,
        linked,
        payload,
        cost.is_some(),
        ability.trigger.is_some(),
    )?;
    output.text(" at the beginning of ");
    append_boundary_subject(
        &mut output,
        boundary,
        if cost.is_some() { "their" } else { "your" },
    );
    if let Some(cost) = cost {
        output.text(" unless they pay ");
        output.token(RulesTextToken::ManaSymbol(ManaSymbol::Generic(cost)));
        output.text(" before that ");
        output.text(boundary_step_name(boundary.step));
        output.text(" step");
    }
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_delayed_combat_block_pump(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
    {
        return Err(invalid("delayed combat-block ability shape"));
    }
    let primary = catalog
        .program(
            ability
                .programs
                .resolution
                .ok_or(invalid("delayed combat-block primary"))?,
        )
        .ok_or(invalid("delayed combat-block primary"))?;
    let untap_color = ProgramDecoder::new(primary)?.delayed_combat_block()?;

    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .ok_or(invalid("delayed combat-block companion"))?;
    let trigger = linked
        .trigger
        .as_ref()
        .ok_or(invalid("delayed combat-block trigger"))?;
    if linked.owner != ability.owner
        || linked.kind != AbilityKind::Triggered
        || !linked.targets.is_empty()
        || ability.programs.continuous.len() != 1
        || linked
            .link
            .is_none_or(|link| link.role != AbilityLinkRole::Pair)
        || trigger.event != TriggerEventKind::BecomesBlocking
        || !(plain_trigger_with_subject(trigger, TriggerSubject::Source)
            || plain_trigger_with_subject(trigger, TriggerSubject::CombatBlocker))
    {
        return Err(invalid("delayed combat-block companion shape"));
    }
    let contribution = catalog
        .program(ability.programs.continuous[0])
        .ok_or(invalid("delayed combat-block contribution"))?;
    if !matches!(
        decode_static_operation(contribution),
        Ok(StaticOperation::ModifyCapturedPowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: 2,
        })
    ) {
        return Err(invalid("delayed combat-block contribution shape"));
    }
    let linked_resolution = catalog
        .program(
            linked
                .programs
                .resolution
                .ok_or(invalid("delayed combat-block resolution"))?,
        )
        .ok_or(invalid("delayed combat-block resolution"))?;
    ProgramDecoder::new(linked_resolution)?.source_pump()?;

    let delayed = "Whenever a creature blocks this turn, it gets +0/+1 until end of turn.";
    Ok(vec![RulesTextToken::Text(untap_color.map_or_else(
        || delayed.to_owned(),
        |color| {
            format!(
                "Untap all {} creatures you control.\n{delayed}",
                super::vocabulary::color_name(color)
            )
        },
    ))])
}

pub(super) fn render_source_combat_sacrifice_damage(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(invalid("source combat sacrifice trigger"))?;
    if trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.additional_events != [TriggerEventKind::BecomesBlocking]
        || trigger.subject != TriggerSubject::Source
        || ability
            .link
            .is_none_or(|link| link.role != AbilityLinkRole::LinkedReference)
        || catalog.linked_ability_pair(ability.id).is_none()
    {
        return Err(invalid("source combat sacrifice schedule"));
    }
    Ok(vec![RulesTextToken::Text(
        "When this creature attacks or blocks, at end of combat, sacrifice it and it deals 5 damage to you."
            .to_owned(),
    )])
}

pub(super) fn render_enchanted_combat_delayed_destroy_counter(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(invalid("enchanted combat delayed-destroy trigger"))?;
    if trigger.event != TriggerEventKind::CombatBlock
        || trigger.subject != TriggerSubject::AttachedObject
        || !matches!(
            trigger.object_filter.as_ref(),
            Some(TargetPredicate::CreatureToughnessAtMost {
                maximum: 3,
                controller: crate::TargetControllerRelation::Any,
            })
        )
        || ability
            .link
            .is_none_or(|link| link.role != AbilityLinkRole::LinkedReference)
        || catalog.linked_ability_pair(ability.id).is_none()
        || !destroyed_target_arms_counter(catalog, ability)
        || catalog
            .linked_ability_with_role(ability.id, crate::DELAYED_FOLLOWUP_LINK_ROLE)
            .is_none()
    {
        return Err(invalid("enchanted combat delayed-counter schedule"));
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever enchanted creature blocks or becomes blocked by a creature with toughness 3 or less, destroy the other creature at end of combat. At the beginning of the next end step, if that creature was destroyed this way, put a +1/+1 counter on the first creature."
            .to_owned(),
    )])
}

fn destroyed_target_arms_counter(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .and_then(|payload| payload.programs.resolution)
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            ProgramDecoder::new(program)
                .and_then(|decoder| {
                    decoder.require_action(
                        vizier_rules::ActionKind::ArmDelayedTriggerAfterTargetDestruction,
                    )
                })
                .is_ok()
        })
}

fn decode_payload(program: &Program) -> Option<Payload> {
    if !program.captures.is_empty() {
        return None;
    }
    let [
        Operation::ConstInt {
            out: quantity,
            value,
        },
        Operation::ProposeEvent { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if quantity.value_type != ValueType::Int
        || value.unsigned_abs() > u64::from(MAXIMUM_BOUNDED_ITEMS)
        || *value == 0
    {
        return None;
    }
    match (kind, program.parameters.as_slice()) {
        (ProposalKind::CreateToken, [definition, controller])
            if program.kind == ProgramKind::Resolution
                && *value > 0
                && definition.value_type == ValueType::Definition
                && controller.value_type == ValueType::Player
                && inputs.as_slice() == [*definition, *controller, *quantity] =>
        {
            Some(Payload::Token(*value))
        }
        (ProposalKind::LifeChange | ProposalKind::Damage, [controller])
            if program.kind == ProgramKind::TriggerResolution
                && controller.value_type == ValueType::Player
                && inputs.as_slice() == [*controller, *quantity]
                && (*kind != ProposalKind::Damage || *value > 0) =>
        {
            Some(Payload::PlayerChange(*kind, *value))
        }
        (ProposalKind::Draw, [controller])
            if program.kind == ProgramKind::TriggerResolution
                && controller.value_type == ValueType::Player
                && inputs.as_slice() == [*controller, *quantity]
                && *value > 0 =>
        {
            Some(Payload::Draw(*value))
        }
        _ => None,
    }
}

fn append_payload(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    linked: &AbilityDefinition,
    payload: Payload,
    affected_player: bool,
    continuation: bool,
) -> Result<(), RulesTextErrorKind> {
    match payload {
        Payload::Token(count) => {
            let [token] = linked.token_definitions.as_slice() else {
                return Err(invalid("one scheduled token"));
            };
            let token = catalog
                .token(*token)
                .ok_or(invalid("scheduled token definition"))?;
            output.text(if affected_player {
                "that player creates "
            } else if continuation {
                "create "
            } else {
                "Create "
            });
            append_token_body(
                output,
                catalog,
                face,
                TokenQuantity::Fixed(count),
                token,
                true,
            )?;
        }
        Payload::PlayerChange(kind, amount) => {
            if !linked.token_definitions.is_empty() {
                return Err(invalid("player-only scheduled payload"));
            }
            if kind == ProposalKind::Damage {
                output.extend(object_subject(catalog, face, false));
                output.text(" deals ");
                output.token(number(amount));
                output.text(if affected_player {
                    " damage to that player"
                } else {
                    " damage to you"
                });
            } else {
                output.text(match (affected_player, amount > 0) {
                    (true, true) => "that player gains ",
                    (true, false) => "that player loses ",
                    (false, true) => "you gain ",
                    (false, false) => "you lose ",
                });
                output.token(number(amount.abs()));
                output.text(" life");
            }
        }
        Payload::Draw(count) => {
            if !linked.token_definitions.is_empty() {
                return Err(invalid("player-only scheduled payload"));
            }
            if count == 1 {
                output.text(if affected_player {
                    "that player draws a card"
                } else if continuation {
                    "draw a card"
                } else {
                    "Draw a card"
                });
            } else {
                output.text(if affected_player {
                    "that player draws "
                } else if continuation {
                    "draw "
                } else {
                    "Draw "
                });
                output.token(number(count));
                output.text(" cards");
            }
        }
    }
    Ok(())
}

fn append_trigger(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
    affected_player: bool,
) -> Result<(), RulesTextErrorKind> {
    let mut filters = trigger.clone();
    filters.subject = TriggerSubject::Any;
    filters.controller_scope = TriggerControllerScope::Any;
    filters.object_filter = None;
    if !plain_trigger(&filters) {
        return Err(invalid("unfiltered scheduling trigger"));
    }
    if affected_player {
        if trigger.event != TriggerEventKind::Damage
            || trigger.subject != TriggerSubject::Source
            || trigger.controller_scope != TriggerControllerScope::Any
            || trigger.object_filter != Some(TargetPredicate::Player)
            || trigger.step.is_some()
            || trigger.from_zone.is_some()
            || trigger.to_zone.is_some()
        {
            return Err(invalid("damage-recipient scheduling binding"));
        }
        output.text("Whenever ");
        output.extend(object_subject(catalog, face, false));
        output.text(" deals damage to a player");
    } else if trigger.event == TriggerEventKind::ZoneChange
        && trigger.subject == TriggerSubject::Source
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.object_filter.is_none()
        && trigger.step.is_none()
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Graveyard)
    {
        output.text("When ");
        output.extend(object_subject(catalog, face, false));
        let creature = catalog
            .registries
            .card_types
            .id_for(crate::PermanentType::Creature.oracle_name());
        output.text(
            if creature.is_some_and(|id| face.type_line.card_types.contains(&id)) {
                " dies"
            } else {
                " is put into a graveyard from the battlefield"
            },
        );
    } else if (trigger.event == TriggerEventKind::ZoneChange
        && trigger.subject == TriggerSubject::Source
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.object_filter.is_none()
        && trigger.step.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone == Some(AbilityZone::Battlefield))
        || (trigger.event == TriggerEventKind::StepOrPhase
            && trigger.subject == TriggerSubject::Any
            && trigger.object_filter.is_none()
            && trigger.from_zone.is_none()
            && trigger.to_zone.is_none())
    {
        super::trigger_render::append_simple_trigger_prefix(
            output, catalog, face, ability, trigger,
        )?;
    } else {
        return Err(invalid("capture-free trigger prefix"));
    }
    Ok(())
}

fn number(value: i64) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(value),
        style: NumberStyle::Digits,
    })
}

fn invalid(contract: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(contract)
}
