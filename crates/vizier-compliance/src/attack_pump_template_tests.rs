//! Recipient proof for captured printed cases and their composed mutants.

const FIXTURE: &str = include_str!("testdata/class-template-proof/attack_pump.json");

pub(super) fn generated_cases_agree_through_both_recipients() {
    crate::class_template_recipient_tests::prove(FIXTURE, 12, 26, 36, 5);
}
