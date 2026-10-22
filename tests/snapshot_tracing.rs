use tracing_mock::{expect, field::ExpectedFields, subscriber};
use woof::{snapshot::*, Conversation, ConversationId};
fn check(name: &str, outcome: &str, run: impl FnOnce()) {
    let span = expect::span().named(name).at_level(tracing::Level::DEBUG);
    let (subscriber, handle) = subscriber::mock()
        .new_span(span.clone().with_fields(ExpectedFields::default().only()))
        .enter(span.clone())
        .event(
            expect::event()
                .at_level(tracing::Level::DEBUG)
                .with_fields(expect::field("outcome").with_value(&outcome).only())
                .with_ancestry(expect::has_contextual_parent(span.clone())),
        )
        .exit(span.clone())
        .drop_span(span)
        .only()
        .run_with_handle();
    tracing::subscriber::with_default(subscriber, run);
    handle.assert_finished();
}
#[test]
fn snapshot_traces_omit_all_content_and_paths() {
    let c = Conversation::new(ConversationId::new("room:PRIVATE").unwrap());
    check("woof.snapshot_encode", "ok", || {
        encode_snapshot(&c, SnapshotLimits::default()).unwrap();
    });
    check("woof.snapshot_encode", "rejected", || {
        assert!(encode_snapshot(
            &c,
            SnapshotLimits {
                max_bytes: 1,
                max_messages: 1
            }
        )
        .is_err());
    });
    let bytes = encode_snapshot(&c, SnapshotLimits::default()).unwrap();
    check("woof.snapshot_decode", "ok", || {
        decode_snapshot(&bytes, SnapshotLimits::default()).unwrap();
    });
    check("woof.snapshot_decode", "rejected", || {
        assert!(decode_snapshot(b"PRIVATE", SnapshotLimits::default()).is_err());
    });
    #[cfg(feature = "std")]
    check("woof.snapshot_load", "rejected", || {
        assert!(load_snapshot(
            "PRIVATE",
            SnapshotLimits {
                max_bytes: 0,
                max_messages: 1
            }
        )
        .is_err());
    });
}

#[cfg(feature = "std")]
#[test]
fn snapshot_save_traces_failed_replacement_without_path() {
    let mut mock = subscriber::mock();
    for (name, outcome) in [
        ("woof.snapshot_encode", "ok"),
        ("woof.snapshot_save", "before_replace"),
    ] {
        let span = expect::span().named(name).at_level(tracing::Level::DEBUG);
        mock = mock
            .new_span(span.clone().with_fields(ExpectedFields::default().only()))
            .enter(span.clone())
            .event(
                expect::event()
                    .at_level(tracing::Level::DEBUG)
                    .with_fields(expect::field("outcome").with_value(&outcome).only())
                    .with_ancestry(expect::has_contextual_parent(span.clone())),
            )
            .exit(span.clone())
            .drop_span(span);
    }
    let (subscriber, handle) = mock.only().run_with_handle();
    tracing::subscriber::with_default(subscriber, || {
        let c = Conversation::new(ConversationId::new("room:PRIVATE").unwrap());
        // Empty path has no file name and cannot create or replace a file.
        assert!(matches!(
            save_snapshot("", &c, SnapshotLimits::default()),
            Err(SnapshotSaveError::BeforeReplace(_))
        ));
    });
    handle.assert_finished();
}
