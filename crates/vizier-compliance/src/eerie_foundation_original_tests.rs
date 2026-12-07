//! Retain the exact hypothetical Eerie proofs alongside printed Room cases.

#[test]
fn original_eerie_room_foundations_agree_through_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "original Eerie first door near miss",
            include_bytes!(
                "testdata/eerie-foundation-original/eerie-room-first-door-near-miss.mtg"
            ),
            include_str!(
                "testdata/eerie-foundation-original/eerie-room-first-door-near-miss.check"
            ),
        ),
        (
            "original Eerie paid full unlock",
            include_bytes!("testdata/eerie-foundation-original/eerie-room-paid-full-unlock.mtg"),
            include_str!("testdata/eerie-foundation-original/eerie-room-paid-full-unlock.check"),
        ),
        (
            "original Eerie cast then unlock",
            include_bytes!("testdata/eerie-foundation-original/eerie-room-cast-then-unlock.mtg"),
            include_str!("testdata/eerie-foundation-original/eerie-room-cast-then-unlock.check"),
        ),
        (
            "original Eerie Room reentry",
            include_bytes!(
                "testdata/eerie-foundation-original/eerie-room-reentry-resets-doors.mtg"
            ),
            include_str!(
                "testdata/eerie-foundation-original/eerie-room-reentry-resets-doors.check"
            ),
        ),
    ]);
}

// Printed door effects only operate on Rooms their controller controls.
// The public paid unlock and Room reentry cases exercise those real limits.
// Keep these exact foreign-Room and all-door transitions on both engine paths.
#[test]
fn original_cross_controller_room_unlock_and_relock_agree_through_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "original cross-controller full unlock and repeat",
            include_bytes!(
                "testdata/eerie-foundation-original/eerie-room-effect-controller-and-repeat.mtg"
            ),
            include_str!(
                "testdata/eerie-foundation-original/eerie-room-effect-controller-and-repeat.check"
            ),
        ),
        (
            "original cross-controller full relock and reunlock",
            include_bytes!("testdata/eerie-foundation-original/eerie-room-relock-unlock.mtg"),
            include_str!("testdata/eerie-foundation-original/eerie-room-relock-unlock.check"),
        ),
    ]);
}
