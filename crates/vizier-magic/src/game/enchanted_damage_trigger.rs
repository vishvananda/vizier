//! Each enchanted creature's combat hit is a separate observation (CR 603.2c).
use super::{
    EngineFault, controlled_combat_player_hits, token_damage_trigger::Input,
    triggers::ObservedTrigger,
};
use crate::state::{ObjectReference, TypedValue};

pub(super) fn collect(input: Input<'_, '_>) -> Result<(), EngineFault> {
    let Input {
        query,
        damage,
        excess: _,
        caused_by,
        source,
        controller,
        ability,
        output,
    } = input;
    let Some(creature) = query.pack.creature_type() else {
        return Ok(());
    };
    let aura = query.pack.catalog().registries.subtypes.id_for("Aura");
    let hits = controlled_combat_player_hits::collect(
        damage,
        |reference| {
            // Attachment membership is only represented for a live object.
            let ObjectReference::Live(subject) = reference else {
                return Ok(false);
            };
            let Some(current) =
                controlled_combat_player_hits::source_characteristics(query, reference)?
            else {
                return Ok(false);
            };
            if current.controller != Some(controller)
                || !current.type_line.card_types.contains(&creature)
            {
                return Ok(false);
            }
            Ok(query.attachments(*subject).into_iter().any(|attachment| {
                query
                    .current_characteristics(attachment)
                    .is_ok_and(|current| {
                        aura.is_some_and(|kind| current.type_line.subtypes.contains(&kind))
                    })
            }))
        },
        |recipient| super::damage_triggers::recipient_in_game(query, recipient),
    )?;
    for (_, player, _) in hits {
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
            controller,
            caused_by,
            captured: vec![TypedValue::Player(player)],
        });
    }
    Ok(())
}
