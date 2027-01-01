use super::{Lowered, Lowering, NodeBody, NodeCapability, Operation, TYPE};
/// Whether the engine captures a player other than the controller as the
/// trigger fires: the turn's player for a step on any turn but the
/// controller's, the player who played a land, and the player a permanent
/// dealt damage to.
pub(super) fn observes_other_player(spec: &crate::TriggerSpec) -> bool {
    (spec.event == crate::TriggerEventKind::AbilityActivated
        && spec.controller_scope == crate::TriggerControllerScope::Any)
        || (spec.event == crate::TriggerEventKind::LandPlayed
            && spec.controller_scope != crate::TriggerControllerScope::SourceController)
        || (spec.event == crate::TriggerEventKind::StepOrPhase
            && spec.controller_scope != crate::TriggerControllerScope::SourceController)
        || (spec.event == crate::TriggerEventKind::Damage
            && matches!(
                spec.subject,
                crate::TriggerSubject::MatchingDamage(watch)
                    if watch.stores_player()
                        && watch.players != vizier_content_magic::DamagedPlayers::Controller
            ))
        || (spec.event == crate::TriggerEventKind::Damage
            && (matches!(
                spec.subject,
                crate::TriggerSubject::Source
                    | crate::TriggerSubject::SourceCombatDamage
                    | crate::TriggerSubject::AttachedCombatDamageRecipient
                    | crate::TriggerSubject::AttachedCreatureCombatDamage
                    | crate::TriggerSubject::AttachedCreatureDamage
                    | crate::TriggerSubject::ControlledEnchantedCreatureCombatDamage
                    | crate::TriggerSubject::ControlledCreatureCombatDamage
                    | crate::TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
                    | crate::TriggerSubject::ControlledCreatureTokensCombatDamage
            ) || matches!(
                spec.observation_condition,
                Some(crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(_))
            ))
            && matches!(
                spec.object_filter,
                Some(
                    crate::TargetSpecPredicate::Player | crate::TargetSpecPredicate::OpponentPlayer
                )
            ))
}

/// Whether an observation of the trigger can store a player other than "you".
fn stores_other_player(trigger: &super::NodeTrigger) -> bool {
    use crate::{TriggerCapture, TriggerControllerScope, TriggerEventKind};
    let specs = || std::iter::once(&trigger.spec).chain(&trigger.alternatives);
    // An attacked player or the controller of a discard's cause can differ
    // from the controller who owns this trigger.
    if trigger.attacker_is_active
        || trigger.captures.as_deref() == Some(&[TriggerCapture::DiscardCauseController])
    {
        return true;
    }
    // An activation always stores its player.
    specs().any(|spec| {
        observes_other_player(spec)
            || (spec.event == TriggerEventKind::AbilityActivated
                && spec.controller_scope != TriggerControllerScope::SourceController)
    }) || (specs()
        .any(|spec| spec.controller_scope != TriggerControllerScope::SourceController)
        // The engine gives each unmarked player input the player of these.
        && matches!(
            trigger.captures.as_deref(),
            Some(
                [TriggerCapture::SpellCaster
                    | TriggerCapture::DrawingPlayer
                    | TriggerCapture::BattlefieldEntryController
                    | TriggerCapture::BattlefieldEntryActor
                    | TriggerCapture::DiscardingPlayer]
            )
        ))
}

/// "You" is the controller of the ability, whoever the event names (rule
/// 109.5). The engine gives a player parameter that the program does not
/// capture to a player that the event stored. So a trigger that can store
/// another player captures "you", whichever frame or owner built its body.
pub(super) fn bind_you(
    lowering: &mut Lowering,
    trigger: &super::NodeTrigger,
    body: &mut NodeBody,
) -> Lowered<()> {
    // The one player of the snow mana procedure is the player who tapped.
    if !stores_other_player(trigger)
        || vizier_content_magic::SnowManaBonus::decode(&body.program).is_some()
        // A creator of a reflexive trigger names its event values by role,
        // which binds every other player to "you".
        || (super::event_roles::creates_reflexive(body)
            || super::event_roles::schedules_created_set(body))
            && vizier_content_magic::reads_event_values(&body.program)
    {
        return Ok(());
    }
    if vizier_content_magic::trigger_controller_parameter(&body.program).is_none() {
        bind_controller(lowering, body)?;
        if vizier_content_magic::trigger_controller_parameter(&body.program).is_some()
            && super::event_roles::exports_player(&body.program)
        {
            return Err(lowering.refuse(
                TYPE,
                &body.targets.len(),
                NodeCapability::Engine("captured controller in a created ability"),
            ));
        }
    }
    // A body that named no event player reads only "you" in a later branch.
    if body.event_player.is_none() {
        let mut later = Vec::new();
        later.extend(body.payment_preparation.as_deref_mut());
        later.extend(body.payment_alternate.as_mut());
        if let Some((paid, declined)) = body.payment_branches.as_deref_mut() {
            later.extend([paid, declined]);
        }
        for program in later {
            let mut branch = NodeBody {
                targets: body.targets.clone(),
                ..NodeBody::from_program(program.clone())
            };
            if vizier_content_magic::trigger_controller_parameter(program).is_none() {
                bind_controller(lowering, &mut branch)?;
                *program = branch.program;
            }
        }
    }
    Ok(())
}

/// A trigger can observe another player: a step observes the turn's player
/// and damage the player it hit. The engine binds a player parameter
/// to that player unless the program captures the ability's controller. The
/// event parameter remains unbound so it reads the observed player.
pub(super) fn bind_controller(lowering: &mut Lowering, body: &mut NodeBody) -> Lowered<()> {
    // The activation observer supplies its actor before the stack object.
    // This counter action reads only the object. Its payment already names
    // the payer independently, so the actor needs no controller capture.
    if body.activated_stack_read
        && body.program
            == vizier_content_magic::attached_trigger_programs::counter_activated_ability()
    {
        return Ok(());
    }
    let players = body
        .program
        .parameters
        .iter()
        .copied()
        .filter(|parameter| {
            parameter.value_type == vizier_rules::ValueType::Player
                && Some(*parameter) != body.event_player
                // The engine gives an announced target to this parameter.
                && !vizier_rules::is_validated_target(&body.program, *parameter)
        })
        .collect::<Vec<_>>();
    let [controller] = players.as_slice() else {
        if players.is_empty() {
            return Ok(());
        }
        return Err(lowering.refuse(
            TYPE,
            &players.len(),
            NodeCapability::Engine("trigger body with two players to bind"),
        ));
    };
    // A bound library choice has already validated its sole player
    // target and converted it to a distinct Target parameter.
    // This deployed proposal takes the announced object, token definition,
    // and controller in that order. The step player must not occupy its
    // controller slot when the trigger fires on another player's turn.
    let target_copy =
        body.program == crate::compiler_token::lower_copy_target(crate::AbilityKind::Triggered);
    let defender_target = body.event_player.is_none()
        && body.targets.iter().any(|target| {
            matches!(
                target.predicate,
                crate::TargetSpecPredicate::DefendingPlayerCreature
                    | crate::TargetSpecPredicate::DefendingPlayerPermanentTypes(_)
            )
        });
    // The program itself says which parameters are targets, so the captured
    // controller cannot take the place of one.
    let validated = vizier_rules::validated_target_slots(&body.program) == body.targets.len();
    if !validated && !body.instruction_library_search && !target_copy && !defender_target {
        return Err(lowering.refuse(
            TYPE,
            &body.targets.len(),
            NodeCapability::Engine("event player beside unchecked targets"),
        ));
    }
    // A timed permission uses the controller as its sole input. An
    // event player would need a separate register or a capture, neither
    // of which the top-exile procedure accepts.
    if vizier_rules::top_exile_play(&body.program).is_some() {
        return Err(lowering.refuse(
            TYPE,
            &players.len(),
            NodeCapability::Engine("exile permission with event player"),
        ));
    }
    // A whole-batch decision may already bind the trigger controller.
    // Keep its existing capture when the event also supplies a player.
    if vizier_content_magic::trigger_controller_parameter(&body.program) == Some(*controller) {
        return Ok(());
    }
    let tag = vizier_rules::next_capture_tag(&body.program.captures);
    body.program.captures.push(vizier_rules::CaptureSpec {
        tag,
        kind: vizier_rules::CaptureKind::ControllerAtCreation,
        value_type: vizier_rules::ValueType::Player,
    });
    body.program.operations.insert(
        0,
        Operation::Capture {
            capture_tag: tag,
            value: *controller,
        },
    );
    Ok(())
}
