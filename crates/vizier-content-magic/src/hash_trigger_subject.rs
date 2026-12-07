use crate::TriggerSubject;

pub(super) const fn tag(subject: TriggerSubject) -> u8 {
    subject.runtime_tag()
}
