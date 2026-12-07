use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn merge_mana_choice_and_payment(
    current: &mut proto::ChoiceSet,
    mut additional: proto::ChoiceSet,
) -> Result<(), &'static str> {
    if *current == proto::ChoiceSet::default() {
        *current = additional;
        return Ok(());
    }

    let payment = additional.payment.take();
    if payment.is_none() || additional != proto::ChoiceSet::default() || current.payment.is_some() {
        return Err("mana production can only combine with an activation payment choice");
    }

    current.payment = payment;
    Ok(())
}
