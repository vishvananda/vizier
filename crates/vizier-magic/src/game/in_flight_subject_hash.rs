use super::{CanonicalHasher, InFlightSubject, hash_object};

pub(super) fn hash_subject(hash: &mut CanonicalHasher, subject: InFlightSubject) {
    match subject {
        InFlightSubject::Cast(object) => {
            hash.tag(1);
            hash_object(hash, object);
        }
        InFlightSubject::PlayLand(object) => {
            hash.tag(13);
            hash_object(hash, object);
        }
        InFlightSubject::CastBack(object) => {
            hash.tag(12);
            hash_object(hash, object);
        }
        InFlightSubject::ActivatedAbility(activation) => {
            hash.tag(2);
            hash_object(hash, activation.source);
            hash.u32(activation.ability_ordinal);
        }
        InFlightSubject::ResolutionAbility(object) => {
            hash.tag(3);
            hash_object(hash, object);
        }
        InFlightSubject::ResolutionSpell(object) => {
            hash.tag(5);
            hash_object(hash, object);
        }
        InFlightSubject::ReturnEntry(object) => {
            hash.tag(14);
            hash_object(hash, object);
        }
        InFlightSubject::SpecialAction(effect) => {
            hash.tag(4);
            hash.u32(effect.slot);
            hash.u32(effect.generation);
        }
        InFlightSubject::TurnUntap(source) => {
            hash.tag(6);
            hash_object(hash, source);
        }
        InFlightSubject::CombatDamage => hash.tag(7),
        InFlightSubject::CombatDamageAssignment => hash.tag(8),
        InFlightSubject::CombatDeclaration => hash.tag(12),
        InFlightSubject::TurnBoundary => hash.tag(9),
        InFlightSubject::OpeningHand => hash.tag(10),
        InFlightSubject::TriggerPlacement(address) => {
            hash.tag(11);
            hash.u32(address.game.index());
            hash.u32(address.flow.slot);
            hash.u32(address.flow.generation);
        }
    }
}
