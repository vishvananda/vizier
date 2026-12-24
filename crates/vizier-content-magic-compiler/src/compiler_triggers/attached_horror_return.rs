//! A Horror attached to this Aura dies and the Aura returns to its owner's hand.
#[cfg(test)]
use crate::TriggerSubject;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_death_return_is_filtered_to_a_horror_creature() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "When enchanted creature dies, if that creature was a Horror, return this card to its owner's hand.",
        );
        let ast = ability.ast;
        let spec = crate::AbilitySpec::from_ast(&ast);
        let trigger = spec.trigger.expect("typed trigger");
        assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
        assert_eq!(trigger.subject, TriggerSubject::AttachedObjectMatching);
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentSubtype(
                "Horror".to_owned()
            ))
        );
    }
}
