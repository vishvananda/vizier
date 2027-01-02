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
    let variables = std::mem::take(&mut additional.variables);
    if (payment.is_none() && variables.is_empty())
        || additional != proto::ChoiceSet::default()
        || current.payment.is_some()
        || !current.variables.is_empty()
    {
        return Err("mana production can only combine with X and an activation payment choice");
    }

    current.payment = payment;
    current.variables = variables;
    Ok(())
}

/// `targeting` names a target group on the cast line, and the choice block
/// adds to it. A block that names target groups states all of them.
pub(super) fn keep_line_targets(
    line: Option<proto::ChoiceSet>,
    mut block: proto::ChoiceSet,
) -> proto::ChoiceSet {
    if block.target_groups.is_empty()
        && let Some(line) = line
    {
        block.target_groups = line.target_groups;
    }
    block
}
