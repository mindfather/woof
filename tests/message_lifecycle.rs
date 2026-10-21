use woof::*;
struct Session {
    actor: ActorId,
    allowed: bool,
}
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.actor
    }
}
impl ConversationModerator for Session {
    fn can_remove(&self, c: &ConversationId, m: &MessageId) -> bool {
        self.allowed && c.as_str() == "conversation:test" && m.as_str() == "message:0"
    }
}
fn session(n: usize, allowed: bool) -> Session {
    Session {
        actor: ActorId::new(format!("actor:{n}")).unwrap(),
        allowed,
    }
}
fn id(n: usize) -> MessageId {
    MessageId::new(format!("message:{n}")).unwrap()
}
fn draft(n: usize, body: &str) -> MessageDraft {
    MessageDraft {
        id: id(n),
        body: body.into(),
        reply_to: None,
    }
}
fn conversation() -> Conversation {
    let mut c = Conversation::new(ConversationId::new("conversation:test").unwrap());
    c.append(&session(0, false), draft(0, "original")).unwrap();
    c
}
#[test]
fn edits_are_cas_checked_and_retries_do_not_revert_later_changes() {
    let owner = session(0, false);
    let mut c = conversation();
    assert_eq!(
        c.edit(&session(1, false), &id(0), 0, "wrong".into()),
        Err(Error::UnauthorizedChange)
    );
    for body in ["", " \n", "a\0b"] {
        assert_eq!(
            c.edit(&owner, &id(0), 0, body.into()),
            Err(Error::InvalidField("message_body"))
        );
    }
    assert_eq!(c.get(&id(0)).unwrap().revision(), 0);
    assert_eq!(
        c.edit(&owner, &id(0), 0, "original".into()),
        Ok(Inserted::AlreadyPresent)
    );
    assert_eq!(
        c.edit(&owner, &id(0), 0, "changed".into()),
        Ok(Inserted::New)
    );
    assert_eq!(
        c.edit(&owner, &id(0), 0, "changed".into()),
        Ok(Inserted::AlreadyPresent)
    );
    assert_eq!(
        c.edit(&owner, &id(0), 1, "changed".into()),
        Ok(Inserted::AlreadyPresent)
    );
    // The no-op did not erase the previous successful operation's retry receipt.
    assert_eq!(
        c.edit(&owner, &id(0), 0, "changed".into()),
        Ok(Inserted::AlreadyPresent)
    );
    assert_eq!(
        c.append(&owner, draft(0, "original")),
        Err(Error::IdConflict)
    );
    assert_eq!(
        c.append(&owner, draft(0, "changed")),
        Err(Error::IdConflict)
    );
    assert_eq!(
        c.edit(&owner, &id(0), 1, "original".into()),
        Ok(Inserted::New)
    );
    assert_eq!(
        c.edit(&owner, &id(0), 0, "changed".into()),
        Err(Error::RevisionConflict)
    );
    assert_eq!(
        c.edit(&owner, &id(0), 0, "original".into()),
        Err(Error::RevisionConflict)
    );
    assert_eq!(c.get(&id(0)).unwrap().revision(), 2);
    assert_eq!(
        c.get(&id(0)).unwrap().data().body.as_deref(),
        Some("original")
    );
}
#[test]
fn tombstones_preserve_replies_cursors_and_do_not_resurrect() {
    let owner = session(0, false);
    let mut c = conversation();
    c.append(
        &owner,
        MessageDraft {
            id: id(1),
            body: "child".into(),
            reply_to: Some(id(0)),
        },
    )
    .unwrap();
    let before = c.get(&id(0)).unwrap().clone();
    assert_eq!(c.remove(&owner, &id(0), 0), Ok(Inserted::New));
    assert_eq!(c.remove(&owner, &id(0), 0), Ok(Inserted::AlreadyPresent));
    assert_eq!(c.get(&id(0)).unwrap().data().body, None);
    assert_eq!(c.get(&id(1)).unwrap().data().reply_to, Some(id(0)));
    assert_eq!(
        c.messages_before(Some(&id(1)), 1).unwrap().messages[0]
            .data()
            .id,
        id(0)
    );
    assert_eq!(
        c.messages_after(Some(&id(0)), 1).unwrap().messages[0]
            .data()
            .id,
        id(1)
    );
    assert_eq!(
        c.edit(&owner, &id(0), 1, "restore".into()),
        Err(Error::MessageRemoved)
    );
    assert_eq!(c.remove(&owner, &id(0), 1), Err(Error::MessageRemoved));
    assert_eq!(
        c.append(&owner, draft(0, "original")),
        Err(Error::IdConflict)
    );
    c.append(
        &owner,
        MessageDraft {
            id: id(2),
            body: "later reply".into(),
            reply_to: Some(id(0)),
        },
    )
    .unwrap();
    assert_eq!(c.len(), 3);
    // Removal is not a promise to erase other owners' prior clones.
    assert_eq!(before.data().body.as_deref(), Some("original"));
}
#[test]
fn moderation_is_target_scoped_and_rechecks_authorization_on_retry() {
    let mut c = conversation();
    let moderator = session(1, true);
    assert_eq!(
        c.moderate_remove(&session(1, false), &id(0), 0),
        Err(Error::UnauthorizedChange)
    );
    assert_eq!(
        c.remove(&moderator, &id(0), 0),
        Err(Error::UnauthorizedChange)
    );
    assert_eq!(c.moderate_remove(&moderator, &id(0), 0), Ok(Inserted::New));
    assert_eq!(
        c.moderate_remove(&moderator, &id(0), 0),
        Ok(Inserted::AlreadyPresent)
    );
    assert_eq!(
        c.moderate_remove(&session(1, false), &id(0), 0),
        Err(Error::UnauthorizedChange)
    );
    assert_eq!(
        c.moderate_remove(&session(2, true), &id(0), 0),
        Err(Error::MessageRemoved)
    );
    assert_eq!(
        c.remove(&session(0, false), &id(0), 0),
        Err(Error::MessageRemoved)
    );
    assert_eq!(
        c.moderate_remove(&moderator, &id(9), 0),
        Err(Error::UnauthorizedChange)
    );
}

#[test]
fn interleaved_messages_have_independent_receipts_and_drop_old_debug_content() {
    let owner = session(0, false);
    let mut c = conversation();
    c.append(&owner, draft(1, "unique removed sentinel"))
        .unwrap();
    c.edit(&owner, &id(0), 0, "first replacement".into())
        .unwrap();
    c.edit(&owner, &id(1), 0, "second replacement sentinel".into())
        .unwrap();
    assert!(!format!("{c:?}").contains("unique removed sentinel"));
    assert_eq!(
        c.edit(&owner, &id(0), 0, "first replacement".into()),
        Ok(Inserted::AlreadyPresent)
    );
    c.remove(&owner, &id(1), 1).unwrap();
    assert!(!format!("{c:?}").contains("second replacement sentinel"));
    assert_eq!(c.get(&id(0)).unwrap().revision(), 1);
    assert_eq!(c.get(&id(1)).unwrap().revision(), 2);
    assert_eq!(
        c.edit(&owner, &id(0), 0, "first replacement".into()),
        Ok(Inserted::AlreadyPresent)
    );
    assert_eq!(
        c.append(&owner, draft(1, "unique removed sentinel")),
        Err(Error::IdConflict)
    );
    assert_eq!(
        c.messages_after(Some(&id(0)), 1).unwrap().messages[0]
            .data()
            .id,
        id(1)
    );
}
