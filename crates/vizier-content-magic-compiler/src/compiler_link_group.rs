//! Compound clauses share a printed ordinal but must own distinct linked groups.
use crate::CompiledAbility;

pub(super) fn unused(face: usize, ordinal: usize, abilities: &[CompiledAbility]) -> u32 {
    let preferred = u32::try_from(ordinal).expect("bounded source ordinal");
    let used = |group| {
        abilities.iter().any(|ability| {
            usize::try_from(ability.face_index).ok() == Some(face)
                && ability.link.is_some_and(|link| link.group == group)
        })
    };
    if !used(preferred) {
        return preferred;
    }
    // Reserve synthetic groups from the opposite end, leaving subsequent
    // printed clause indices unchanged.
    (0..=u32::MAX)
        .rev()
        .find(|group| !used(*group))
        .expect("bounded linked group count")
}
