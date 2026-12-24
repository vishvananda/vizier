#[test]
fn keyword_loss_layer_order_and_expiration_agree_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "one locked target",
            include_bytes!("testdata/generic-keyword-loss-loss.mtg"),
            include_str!("testdata/generic-keyword-loss-loss.check"),
        ),
        (
            "later grant",
            include_bytes!("testdata/generic-keyword-loss-grant_after.mtg"),
            include_str!("testdata/generic-keyword-loss-grant_after.check"),
        ),
        (
            "later loss",
            include_bytes!("testdata/generic-keyword-loss-loss_after.mtg"),
            include_str!("testdata/generic-keyword-loss-loss_after.check"),
        ),
        (
            "cleanup expiration",
            include_bytes!("testdata/generic-keyword-loss-expires.mtg"),
            include_str!("testdata/generic-keyword-loss-expires.check"),
        ),
        (
            "source loses defender",
            include_bytes!("testdata/generic-keyword-loss-source_active.mtg"),
            include_str!("testdata/generic-keyword-loss-source_active.check"),
        ),
        (
            "source loss expires",
            include_bytes!("testdata/generic-keyword-loss-source_expires.mtg"),
            include_str!("testdata/generic-keyword-loss-source_expires.check"),
        ),
    ]);
}
