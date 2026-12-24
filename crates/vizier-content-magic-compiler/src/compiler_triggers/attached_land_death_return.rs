#[cfg(test)]
use crate::{AbilityZone, PermanentType, TriggerSubject};
#[cfg(test)]
pub(super) use tests::assert_contract;

#[cfg(test)]
pub(crate) mod tests {
    use super::{AbilityZone, PermanentType, TriggerSubject};

    pub(crate) fn assert_contract() {
        returns_the_dying_attached_land_to_its_owners_hand();
    }

    pub(crate) fn attached_land_dies_and_returns_the_captured_card() {
        returns_the_dying_attached_land_to_its_owners_hand();
    }

    fn returns_the_dying_attached_land_to_its_owners_hand() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "land",
            "When enchanted land dies, return that card to its owner's hand.",
        );
        let trigger = ability.spec.trigger.expect("land death trigger");
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert_eq!(trigger.from_zone, Some(AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, Some(AbilityZone::Graveyard));
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land
            ]))
        );
    }
}
