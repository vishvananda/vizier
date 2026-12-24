use crate::TriggerSubject;

pub(super) fn hash(hash: &mut vizier_core::CanonicalHasher, subject: TriggerSubject) {
    hash.tag(subject.runtime_tag());
    if let TriggerSubject::MatchingDamage(watch) = subject
        && watch.fixed_tag().is_none()
    {
        hash.u32(u32::from(watch.code()));
    }
}
