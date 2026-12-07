use super::*;

#[test]
fn snapshot_renders_an_opaque_face_down_permanent() {
    let mut kernel = connected_kernel();
    let mut projected = snapshot(4, 4_000_001);
    let client = projected.client.as_mut().expect("client state");
    client.battlefield.push(mtg::VisiblePermanent {
        lineage: 1,
        handle: Some(core::ViewHandle { value: 41 }),
        definition: None,
        token_definition: None,
        owner: Some(core::PlayerId { value: 1 }),
        controller: Some(core::PlayerId { value: 1 }),
        power: Some(2),
        toughness: Some(2),
        face_down: true,
        ..mtg::VisiblePermanent::default()
    });
    client.permanent_details.push(mtg::VisiblePermanentDetail {
        handle: Some(core::ViewHandle { value: 41 }),
        ..mtg::VisiblePermanentDetail::default()
    });

    let output = kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(projected),
                }),
            )
            .encode_to_vec(),
        )
        .expect("face-down snapshot");

    let permanent = &output.model.battlefield[0];
    assert_eq!(permanent.definition, None);
    assert!(permanent.face_down);
}
