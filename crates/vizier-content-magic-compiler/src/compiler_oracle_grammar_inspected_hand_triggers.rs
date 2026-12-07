//! Reuse the trigger's existing event and controller binding for the library body.
use oracle_ir_grammar::model::{
    ir::{
        Announcement, EventSpec, ObjectEvent, ObjectFilter, ObjectRef, ObjectSet, PlayerEvent,
        PlayerRef, PlayerSet, Program, Recipients, SpellEvent,
    },
    mtg_types::CardType,
};

use crate::{
    AbilityAst, PermanentType, TargetSpecPredicate, TriggerControllerScope, TriggerSubject,
    ability_spec::trigger_ast, compiler_triggers,
};

use super::super::super::{
    Lowered, Source, entry_matching::entry_filter, is_source_entry, observed_pump::cast_or_copy,
    zone_triggers::is_source_death,
};
use super::{MECHANIC, effect};

pub(in super::super::super) fn lower(
    event: &EventSpec,
    announcement: &Announcement,
    body: &Program,
    source: Source<'_>,
) -> Option<Lowered> {
    let effect = effect(announcement, body)?;
    let labelled = |word: &str| source.clause.is_some_and(|clause| clause.starts_with(word));
    let (syntax, ast) = match event {
        event if is_source_entry(event) => (
            "trigger.entry_inspected_library_card_to_hand",
            compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]),
        ),
        event if is_source_death(event) => (
            "trigger.death_inspected_library_card_to_hand",
            compiler_triggers::source_death_trigger_ast(effect),
        ),
        EventSpec::Object {
            event: ObjectEvent::Attacks,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        } => (
            "trigger.attack_inspected_library_card_to_hand",
            trigger_ast(
                compiler_triggers::source_attack_draw::source_attack_trigger(),
                vec![effect],
            ),
        ),
        EventSpec::Player {
            event: PlayerEvent::DayNightChanges,
            players: PlayerSet::All,
            objects: None,
        } => (
            "trigger.day_night_inspected_library_card_to_hand",
            trigger_ast(
                crate::compiler_day_entry::day_night_change_trigger(),
                vec![effect],
            ),
        ),
        EventSpec::AnyOf(events) if cast_or_copy(events) => {
            return compiler_triggers::magecraft::trigger(
                vec![effect],
                None,
                labelled("Magecraft — "),
            );
        }
        EventSpec::Spell {
            event: SpellEvent::Cast,
            players: PlayerSet::One(PlayerRef::AbilityController),
            spells: ObjectFilter::TargetsAny(recipients),
        } if matches!(
            recipients.as_ref(),
            Recipients::Objects(ObjectSet::One(ObjectRef::Source))
        ) =>
        {
            return Some(compiler_triggers::heroic::trigger(
                vec![effect],
                labelled("Heroic — "),
            ));
        }
        event
            if matches!(
                entry_filter(event, false),
                Some(ObjectFilter::CardType(CardType::Enchantment))
            ) =>
        {
            let mut ast = compiler_triggers::source_entry_trigger_ast(
                None,
                Some(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Enchantment,
                ])),
                vec![effect],
            );
            let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
                return None;
            };
            trigger.subject = TriggerSubject::Any;
            trigger.controller_scope = TriggerControllerScope::SourceController;
            return Some((
                ast,
                "trigger.enchantment_entry",
                if labelled("Constellation — ") {
                    "trigger.constellation"
                } else {
                    "trigger.enchantment_entry"
                },
            ));
        }
        _ => return None,
    };
    Some((ast, syntax, MECHANIC))
}
