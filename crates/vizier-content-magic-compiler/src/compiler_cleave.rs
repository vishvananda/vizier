//! Cleave's only textual transformation (CR 702.148): brackets are notation,
//! their contents remain in the ordinary form and are absent in the paid form.
//! Both results reenter the normal selector grammar and typed effect compiler.
#[cfg(test)]
pub(super) fn forms(text: &str) -> Result<(String, String), &'static str> {
    let mut normal = String::new();
    let mut cleaved = String::new();
    let mut bracket = false;
    for ch in text.chars() {
        match ch {
            '[' if !bracket => bracket = true,
            ']' if bracket => bracket = false,
            '[' | ']' => return Err("unbalanced or nested cleave brackets"),
            _ => {
                normal.push(ch);
                if !bracket {
                    cleaved.push(ch);
                }
            }
        }
    }
    if bracket {
        return Err("unclosed cleave bracket");
    }
    Ok((normalize(&normal), normalize(&cleaved)))
}

#[cfg(test)]
fn normalize(text: &str) -> String {
    text.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}
