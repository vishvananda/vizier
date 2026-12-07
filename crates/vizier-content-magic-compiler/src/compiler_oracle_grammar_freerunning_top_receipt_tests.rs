use super::{PaidAlternateTop, freerunning_top, ir};

#[test]
fn exact_printed_freerunning_selects_bounded_top_and_same_receipt() {
    let row: serde_json::Value =
        serde_json::from_str(include_str!("testdata/monastery-raid-v240.json")).unwrap();
    let printed = &row["readings"][0]["card"]["abilities"][1];
    let classify = |source: &serde_json::Value| {
        let ability: ir::Ability = serde_json::from_value(source.clone()).unwrap();
        let ir::Ability::Spell { announcement, body } = ability else {
            return None;
        };
        freerunning_top(&announcement, &body)
    };
    assert_eq!(
        classify(printed),
        Some(PaidAlternateTop { ordinary_count: 2 })
    );
    let mut wrong_receipt = printed.clone();
    wrong_receipt["args"]["body"]["instructions"][3]["args"]["operation"]["args"]["changes"][0]["args"]
        ["PlayPermission"]["cards"]["args"]["result"] = 0.into();
    assert_eq!(classify(&wrong_receipt), None);
    let mut wrong_paid = printed.clone();
    wrong_paid["args"]["body"]["instructions"][0]["args"]["condition"]["args"] = "CostPaid".into();
    assert_eq!(classify(&wrong_paid), None);
    let mut wrong_side = printed.clone();
    wrong_side["args"]["body"]["instructions"][0]["args"]["then"]["instructions"][0]["args"]["operation"]
        ["args"]["objects"]["args"]["from"] = "Bottom".into();
    assert_eq!(classify(&wrong_side), None);
}
