use vizier_content_magic_compiler::CardSource;

pub(super) fn expected_oracle_text(source: &CardSource) -> Result<String, &'static str> {
    if let Some(text) = &source.oracle_text {
        return Ok(text.clone());
    }
    if source.layout != "split" || source.card_faces.len() != 2 {
        return Err("assigned source has no Oracle text");
    }
    source
        .card_faces
        .iter()
        .map(|face| {
            face.oracle_text
                .as_deref()
                .ok_or("split half has no Oracle text")
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|halves| halves.join("\n//\n"))
}
