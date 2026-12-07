use super::{ComplianceError, Cursor, proto};

pub(super) fn attacker_list(
    cursor: &mut Cursor<'_>,
) -> Result<(Vec<String>, Vec<proto::AttackerDefenderChoice>), ComplianceError> {
    let mut attackers = Vec::new();
    let mut defenders = Vec::new();
    cursor.symbol("[")?;
    while !cursor.peek_symbol("]") {
        let attacker = cursor.alias()?.to_owned();
        if cursor.peek_symbol("->") {
            cursor.symbol("->")?;
            defenders.push(proto::AttackerDefenderChoice {
                attacker: attacker.clone(),
                defender: Some(cursor.target()?),
            });
        }
        attackers.push(attacker);
        if !cursor.peek_symbol(",") {
            break;
        }
        cursor.symbol(",")?;
    }
    cursor.symbol("]")?;
    Ok((attackers, defenders))
}
