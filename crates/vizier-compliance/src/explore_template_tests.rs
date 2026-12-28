//! Paired recipient proof for captured printed explore instances.
const FIXTURE: &str = include_str!("testdata/class-template-proof/explore.json");

pub(super) fn generated_cases_agree_through_both_recipients() {
    crate::class_template_recipient_tests::prove(FIXTURE, 6, 30, 30, 0);
}
