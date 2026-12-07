#[test]
fn session_can_resume_after_welcome_before_its_first_projection() {
    let mut kernel = ClientKernel::new(&MATCH_ID, &CONNECTION_ID).expect("kernel");
    kernel.start().expect("start");
    kernel
        .ingest_server_frame(
            &server(
                1,
                0,
                server_envelope::Payload::Welcome(ServerWelcome {
                    selected: Some(version()),
                    content: Some(content()),
                    capabilities: capabilities(),
                    resume_token: vec![9; 32],
                    limits: Some(limits()),
                    actor: Some(core::ActorId { value: 17 }),
                }),
            )
            .encode_to_vec(),
        )
        .expect("welcome");
    let checkpoint = kernel.checkpoint_json().expect("checkpoint");
    let mut restored =
        ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &checkpoint).expect("restore");
    let output = restored
        .apply_intent(UiIntent::Resume {
            resume_token: "09".repeat(32),
        })
        .expect("resume before projection");
    let envelope = sent_envelope(&output);
    let client_envelope::Payload::Resume(resume) = envelope.payload.expect("payload") else {
        panic!("resume payload")
    };
    assert_eq!(resume.last_server_message_seq, 1);
    assert_eq!(resume.projection_epoch, 0);
    assert_eq!(resume.applied_revision.expect("revision").value, 0);
    assert_eq!(resume.applied_event.expect("event").value, 0);
}
