//! Refusal checks for temporary exile durations and frames.

/// Rule 610.3: the exile ends when an opponent becomes the monarch.
#[test]
fn an_exile_lasts_until_an_opponent_becomes_the_monarch() {
    let audit = super::tests::audit(
        "Creature — Human",
        "When this creature enters, exile target creature an opponent controls until an opponent becomes the monarch.",
    );
    assert!(audit.iter().all(super::AbilityAudit::admitted), "{audit:?}");
}
