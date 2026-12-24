//! Entry sees the spell's kicker choice; its keyword grant is locked to the new object.
use super::{EngineFault, MagicEngine, query::RulesQuery};
use crate::state::{Duration, MagicEventKind, ObjectReference, ObjectRole};
use vizier_content_magic::StaticOperation;
use vizier_core::ObjectId;

pub(super) fn was_kicked(query: RulesQuery<'_>, source: &ObjectReference) -> bool {
    let ObjectReference::Live(object) = source else {
        return false;
    };
    query.object(*object).is_some_and(
        |object| matches!(&object.role, ObjectRole::Spell(spell) if spell.choices.times_kicked > 0),
    )
}

pub(super) fn append_keywords(
    engine: &MagicEngine,
    spell: ObjectId,
    permanent: ObjectId,
    abilities: &[vizier_content_magic::AbilityDefId],
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if !was_kicked(engine.rules_query(), &ObjectReference::Live(spell)) {
        return Ok(());
    }
    if super::face_down_cast::is_face_down(engine, spell) {
        return Ok(());
    }
    let controller = engine.controller(spell).ok_or(EngineFault::SpellOwner)?;
    for ability in abilities {
        let ability = engine
            .pack
            .catalog()
            .ability(*ability)
            .ok_or(EngineFault::AbilityDefinition)?;
        let Some(program) = ability.programs.replacement else {
            continue;
        };
        let decoded = engine
            .pack
            .catalog()
            .program(program)
            .and_then(|p| vizier_content_magic::decode_static_operation(p).ok());
        let Some(StaticOperation::EntersWithCountersIfKicked {
            keyword: Some(keyword),
            ..
        }) = decoded
        else {
            continue;
        };
        // "Kicked with its [cost] kicker" is the condition of the ability.
        if let Some(condition) = ability.programs.condition
            && !super::condition_program::holds_for_entry(
                engine.rules_query(),
                condition,
                spell,
                controller,
            )?
        {
            continue;
        }
        let keyword = engine
            .pack
            .catalog()
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .ok_or(EngineFault::Characteristics)?;
        let created = mutations
            .iter()
            .filter(|event| matches!(event, MagicEventKind::EffectCreated(_)))
            .count();
        let id = engine
            .state
            .effects()
            .next_ids_with_limit(created + 1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::EffectIdentity)?[created];
        let MagicEventKind::EffectCreated(mut grant) = engine.rules_query().keyword_effect(
            id,
            &ObjectReference::Live(permanent),
            controller,
            program,
            permanent,
            keyword,
        ) else {
            unreachable!("keyword grant creates an effect");
        };
        grant.duration = Duration::Permanent;
        mutations.push(MagicEventKind::EffectCreated(grant));
    }
    Ok(())
}
