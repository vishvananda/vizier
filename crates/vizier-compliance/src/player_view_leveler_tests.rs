use super::{compare, compare_rejection, compare_source_using};
pub(super) fn assert_bands_and_timing() {
    for case in [
        "leveler-bands",
        "leveler-counter-loss",
        "leveler-activated-band",
        "leveler-reject-ability-below-band",
        "leveler-reject-end-step",
        "leveler-reject-opponent-turn",
        "leveler-reject-trample-below-band",
    ] {
        let relative = format!("compliance/cases/foundation/05-effects/{case}.mtg");
        if matches!(
            case,
            "leveler-reject-ability-below-band"
                | "leveler-reject-end-step"
                | "leveler-reject-opponent-turn"
        ) {
            compare_rejection(&relative);
        } else {
            compare(&relative);
        }
    }
    let source = include_bytes!("../../../compliance/cases/sets/ROE/beastbreaker-of-bala-ged.mtg");
    let mut run = crate::adapter::fixture_session_for_sources(&[source]).unwrap();
    compare_source_using("beastbreaker-of-bala-ged.mtg", source, &mut run);
}
