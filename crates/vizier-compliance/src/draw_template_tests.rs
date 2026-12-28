//! Recipient proof for captured printed draw cases and legal mutants.
//! Existing `DrawProposal`, target validation and continuous-effect owners are reused.
//! Every issued action is checked through both serialized views and independent roots.
//! Foundation subjects: `spell_draw_untargeted`, `spell_draw_pump` and `spell_draw_damage`;
//! the targeted templates include the departing-target negative draw boundary.

const FIXTURE: &str = include_str!("testdata/class-template-proof/draw.json");

pub(crate) fn generated_cases_agree_through_both_recipients() {
    crate::class_template_recipient_tests::prove(FIXTURE, 12, 24, 30, 3);
}
