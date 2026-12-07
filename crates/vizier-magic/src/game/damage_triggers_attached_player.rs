// Capture contracts for damage to players by an attached incarnation.
#[derive(Clone, Copy)]
enum PlayerDamageCapture {
    ControllerAmount,
    Recipient,
    RecipientAmount,
    Subject,
}
#[derive(Clone, Copy)]
struct PlayerDamageContract {
    combat_only: bool,
    creature_only: bool,
    capture: PlayerDamageCapture,
}
fn player_damage_contract(subject: TriggerSubject) -> Option<PlayerDamageContract> {
    let capture = match subject {
        TriggerSubject::AttachedObjectCombatDamage => PlayerDamageCapture::ControllerAmount,
        TriggerSubject::AttachedCombatDamageRecipient
        | TriggerSubject::AttachedCreatureCombatDamage => PlayerDamageCapture::Recipient,
        TriggerSubject::AttachedCreatureDamage => PlayerDamageCapture::RecipientAmount,
        TriggerSubject::EnchantedCreatureCombatDamage => PlayerDamageCapture::Subject,
        _ => return None,
    };
    Some(PlayerDamageContract {
        combat_only: subject != TriggerSubject::AttachedCreatureDamage,
        creature_only: matches!(subject, TriggerSubject::AttachedCreatureDamage | TriggerSubject::AttachedCreatureCombatDamage),
        capture,
    })
}
fn collect_player_damage(
    input: Input<'_, '_>,
    attached: vizier_core::ObjectId,
    contract: PlayerDamageContract,
) -> Result<(), EngineFault> {
    let Input { query, damage, caused_by, output, source, controller, ability, trigger } = input;
    if contract.creature_only {
        let Some(creature) = query.pack.creature_type() else { return Ok(()); };
        let current = query.current_characteristics(attached).map_err(|_| EngineFault::Characteristics)?;
        if !current.type_line.card_types.contains(&creature) { return Ok(()); }
        let Some(aura) = query.pack.catalog().registries.subtypes.id_for("Aura") else { return Ok(()); };
        if !query.current_characteristics(source).is_ok_and(|current| current.type_line.subtypes.contains(&aura)) {
            return Ok(());
        }
    }
    for assignment in &damage.assignments {
        if (contract.combat_only && !assignment.combat)
            || !query.object_reference_matches(&assignment.source, attached)
            || (contract.creature_only && !matches!(assignment.source, ObjectReference::Live(_))) {
            continue;
        }
        for recipient in &assignment.recipients {
            let DamageRecipient::Player { player, amount, .. } = recipient else { continue; };
            let filter_matches = trigger.object_filter == Some(TargetPredicate::Player)
                || (trigger.object_filter == Some(TargetPredicate::OpponentPlayer)
                    && query.players_are_opponents(controller, *player));
            if *amount <= crate::state::GameInt::ZERO
                || !super::recipient_in_game(query, recipient) || !filter_matches { continue; }
            let captured = match contract.capture {
                PlayerDamageCapture::ControllerAmount => vec![TypedValue::Player(controller), TypedValue::Integer(*amount)],
                PlayerDamageCapture::Recipient => vec![TypedValue::Player(*player)],
                PlayerDamageCapture::RecipientAmount => vec![TypedValue::Player(*player), TypedValue::Integer(*amount)],
                PlayerDamageCapture::Subject => vec![TypedValue::Object(assignment.source.clone())],
            };
            output.push(ObservedTrigger { address: query.address(), ability: ability.clone(),
                source: ObjectReference::Live(source), controller, caused_by, captured });
        }
    }
    Ok(())
}
