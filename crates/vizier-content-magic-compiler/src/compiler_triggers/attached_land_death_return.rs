#[cfg(test)]
use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, TriggerSubject, ZoneMoveDestination,
};
#[cfg(test)]
pub(super) use tests::assert_contract;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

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
        let ast = ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.subject == TriggerSubject::AttachedObject
                    && trigger.from_zone == Some(AbilityZone::Battlefield)
                    && trigger.to_zone == Some(AbilityZone::Graveyard)
                    && trigger.object_filter == Some(crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]))
                    && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject {
                        destination: ZoneMoveDestination::OwnerHand,
                        ..
                    })])
        ));
    }
}
