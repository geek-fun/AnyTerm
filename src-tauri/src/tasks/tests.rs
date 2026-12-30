use super::*;
use serde_json::json;

const CHECK: &str = "anyterm__host_resources";
const SHELL: &str = "anyterm__run_command";

fn client(session: &str) -> Owner {
    Owner::Mcp("Diagnostics".into(), session.into())
}
fn target(id: &str) -> Target {
    Target {
        session_id: Some(id.into()),
        connection_id: "host".into(),
        revisions: vec![1, 3],
        ..Default::default()
    }
}
fn pending(book: &Tasks, owner: Owner, id: &str, cap: &str) -> Ticket {
    let t = book.start(owner, target(id), cap, &json!({})).unwrap();
    t.waiting(Duration::from_secs(20)).unwrap();
    t
}
fn phase(t: &Ticket) -> Phase {
    t.tasks
        .lock()
        .entries
        .iter()
        .find(|i| i.id == t.id)
        .unwrap()
        .phase
}

#[test]
fn identical_actions_cannot_consume_a_predecessors_decision() {
    let book = Tasks::default();
    for outcome in [
        Phase::Expired,
        Phase::Rejected,
        Phase::Cancelled,
        Phase::Succeeded,
    ] {
        let a = pending(&book, client("one"), "term", SHELL);
        match outcome {
            Phase::Expired => {
                book.lock().entries.front_mut().unwrap().deadline = Some(Instant::now());
                assert!(!a.active());
            }
            Phase::Rejected => a.decide(&a.request, false).unwrap(),
            Phase::Cancelled => drop(a.guard()),
            _ => {
                a.decide(&a.request, true).unwrap();
                a.dispatch().unwrap();
                a.running(None);
                a.output();
                a.complete(Some(0));
            }
        }
        let b = pending(&book, client("one"), "term", SHELL);
        assert_ne!(a.request, b.request);
        for answer in [true, false] {
            assert!(a.decide(&a.request, answer).is_err());
            assert!(b.decide(&a.request, answer).is_err());
        }
        assert_eq!(phase(&a), outcome);
        assert!(a.dispatch().is_err());
        assert!(b.dispatch().is_err());
        assert_eq!(phase(&b), Phase::WaitingApproval);
        b.decide(&b.request, true).unwrap();
        b.dispatch().unwrap();
        assert!(b.dispatch().is_err());
        b.complete(None);
    }
}

#[test]
fn concurrent_decisions_and_acknowledgements_are_one_shot() {
    let b = Tasks::default();
    let t = pending(&b, client("one"), "a", SHELL);
    let barrier = std::sync::Barrier::new(2);
    let (a, d) = std::thread::scope(|s| {
        let a = s.spawn(|| {
            barrier.wait();
            t.decide(&t.request, true)
        });
        let d = s.spawn(|| {
            barrier.wait();
            t.decide(&t.request, false)
        });
        (a.join().unwrap(), d.join().unwrap())
    });
    assert_ne!(a.is_ok(), d.is_ok());
    assert_eq!(t.dispatch().is_ok(), a.is_ok());
    assert!(t.dispatch().is_err());
    t.running(None);
    t.running(None);
    t.output();
    t.output();
    drop(t.guard());
    t.complete(Some(0));
    assert_eq!(
        phase(&t),
        if a.is_ok() {
            Phase::Unknown
        } else {
            Phase::Rejected
        }
    );
    let b = b.lock();
    let row = &b.entries[0];
    assert_eq!(
        row.events
            .iter()
            .filter(|e| e.phase == Phase::Running)
            .count(),
        usize::from(a.is_ok())
    );
    assert!(row
        .events
        .iter()
        .enumerate()
        .all(|(i, e)| e.sequence == i as u64 + 1));
}

#[test]
fn assistant_owner_revision_capability_and_payload_must_all_match() {
    let book = Tasks::default();
    let args = json!({"command":"printf test","background":false});
    let t = book
        .start(
            Owner::Assistant("thread".into()),
            target("one"),
            SHELL,
            &args,
        )
        .unwrap();
    let lookup = |target: &Target, owner: &str, cap: &str, args: &serde_json::Value| {
        book.lookup(&t.id, target, owner, cap, args).is_some()
    };
    assert!(lookup(&t.target, "thread", SHELL, &args));
    let mut changed = t.target.clone();
    changed.revisions[0] += 1;
    assert!(!lookup(&changed, "thread", SHELL, &args));
    assert!(!lookup(&target("two"), "thread", SHELL, &args));
    assert!(!lookup(&t.target, "thread", CHECK, &args));
    assert!(!lookup(&t.target, "other", SHELL, &args));
    assert!(!lookup(
        &t.target,
        "thread",
        SHELL,
        &json!({"command":"printf test","background":true})
    ));
}

#[test]
fn grant_is_bounded_by_origin_target_capability_and_deadline() {
    let b = Tasks::default();
    let a = pending(&b, client("a"), "one", CHECK);
    assert!(a.allow_diagnostic().is_err());
    a.decide(&a.request, true).unwrap();
    a.allow_diagnostic().unwrap();
    let new = |o, id, cap| b.start(client(o), target(id), cap, &json!({})).unwrap();
    assert!(new("a", "one", CHECK).diagnostic());
    assert!(!new("b", "one", CHECK).diagnostic());
    assert!(!new("a", "two", CHECK).diagnostic());
    assert!(!new("a", "one", SHELL).diagnostic());
    b.lock().diagnostics.values_mut().next().unwrap().1 = Instant::now();
    assert!(!new("a", "one", CHECK).diagnostic());
    b.control("endGrant", Some(&a.id)).unwrap();
    assert!(b.lock().diagnostics.is_empty());
}

#[test]
fn takeover_retains_other_sessions_and_revoke_withholds_prior_job_results() {
    let b = Tasks::default();
    let a = pending(&b, client("one"), "a", SHELL);
    let a2 = pending(&b, client("one"), "a", SHELL);
    let other = pending(&b, client("one"), "b", SHELL);
    let peer = pending(&b, client("other"), "a", SHELL);
    a.decide(&a.request, true).unwrap();
    a.dispatch().unwrap();
    a.running(Some("job"));
    b.control("takeOver", Some(&a.id)).unwrap();
    assert_eq!(phase(&a), Phase::Running);
    assert_eq!(phase(&a2), Phase::Revoked);
    assert!(!b.allowed(&client("one"), Some("a")));
    assert!(b.allowed(&client("one"), Some("b")));
    assert!(other.active() && peer.active());
    b.control("revoke", Some(&a.id)).unwrap();
    assert_eq!(phase(&a), Phase::Unknown);
    assert!(!other.active());
    assert!(peer.active());
    b.control("resume", Some(&a.id)).unwrap();
    assert!(!a.can_release());
    b.control("revokeAll", None).unwrap();
    assert!(!peer.active());
    assert!(!b.allowed(&Owner::Assistant("thread".into()), Some("term")));
    b.control("resumeAll", None).unwrap();
    assert!(!peer.active());
    assert!(b.allowed(&client("other"), Some("a")));
}

#[test]
fn bounded_history_and_clear_do_not_restore_access_or_serialize_payloads() {
    let b = Tasks::default();
    let a = pending(&b, client("private-session"), "a", SHELL);
    b.control("revoke", Some(&a.id)).unwrap();
    for _ in 0..LIMIT + 20 {
        let t = b
            .start(
                client("private-other"),
                target("two"),
                SHELL,
                &json!({"password":"synthetic-private"}),
            )
            .unwrap();
        t.dispatch().unwrap();
        t.complete(Some(0));
    }
    assert_eq!(b.lock().entries.len(), LIMIT);
    let text = serde_json::to_string(&b.lock().entries).unwrap();
    assert!(!text.contains("private"));
    assert!(!text.contains("payload"));
    b.control("clear", None).unwrap();
    assert!(b.lock().entries.is_empty());
    assert!(!b.allowed(&client("private-session"), Some("a")));
    assert!(a.dispatch().is_err());
}

#[test]
fn file_preview_requires_the_same_authorized_read_and_does_not_trust_model_baselines() {
    let b = Tasks::default();
    let read = b
        .start(client("a"), target("one"), "anyterm__sftp_read", &json!({}))
        .unwrap();
    read.dispatch().unwrap();
    read.remember_read(
        "/config",
        &crate::sftp::Document {
            text: "token=old-sensitive\nport=42".into(),
            revision: "r1".into(),
        },
    );
    read.finish(Phase::Succeeded, "response");
    let write = |o| pending(&b, client(o), "one", "anyterm__sftp_write");
    let a = write("a");
    let args = json!({"path":"/config","revision":"r1","previous":"untrusted","content":"token=new-sensitive\nport=43"});
    let view = a.preview(&args);
    assert_eq!(view["previous"], "token=[redacted]\nport=42");
    assert!(!view.to_string().contains("sensitive"));
    assert!(write("b").preview(&args).get("previous").is_none());
    let mut stale = args.clone();
    stale["revision"] = "r2".into();
    assert!(a.preview(&stale).get("previous").is_none());
    b.interrupt(Some("one"), "locked");
    assert!(a.preview(&args).get("previous").is_none());
}

#[test]
fn job_actions_share_one_task_without_reusing_a_request() {
    let b = Tasks::default();
    let t = pending(&b, client("a"), "one", SHELL);
    t.decide(&t.request, true).unwrap();
    t.dispatch().unwrap();
    t.running(Some("job"));
    let p = b
        .start(
            client("a"),
            target("one"),
            crate::jobs::JOB,
            &json!({"job_id":"job"}),
        )
        .unwrap();
    assert_eq!(b.lock().entries[0].task_id, t.id);
    assert_ne!(t.request, p.request);
    let f = b
        .start(
            client("b"),
            target("one"),
            crate::jobs::JOB,
            &json!({"job_id":"job"}),
        )
        .unwrap();
    assert_eq!(b.lock().entries[0].task_id, f.id);
}

#[test]
fn unsharing_and_resharing_cannot_restore_a_lease_or_old_review() {
    let b = Tasks::default();
    let check = pending(&b, client("one"), "a", CHECK);
    check.decide(&check.request, true).unwrap();
    check.allow_diagnostic().unwrap();
    let write = pending(&b, client("one"), "a", "anyterm__sftp_write");
    let manual = pending(&b, Owner::Assistant("conversation".into()), "a", SHELL);
    b.revoke_mcp(None, Some("a"));
    assert!(!check.active() && !write.active() && manual.active());
    assert!(!pending(&b, client("one"), "a", CHECK).diagnostic());
    assert!(write.decide(&write.request, true).is_err());
}

#[test]
fn opening_a_terminal_attaches_only_the_approved_runtime_session() {
    let b = Tasks::default();
    let t = b
        .start(
            client("a"),
            Target::default(),
            "anyterm__open_session",
            &json!({}),
        )
        .unwrap();
    t.waiting(Duration::from_secs(30)).unwrap();
    t.decide(&t.request, true).unwrap();
    t.dispatch().unwrap();
    t.await_terminal("terminal-one").unwrap();
    assert_eq!(phase(&t), Phase::WaitingInput);
    assert!(t.await_terminal("terminal-two").is_err());
    b.interrupt(Some("terminal-one"), "disconnected");
    assert_eq!(phase(&t), Phase::Unknown);
}

#[test]
fn global_stop_is_idempotent_and_survives_a_restart() {
    let dir = std::env::temp_dir().join(format!("anyterm-tasks-{}", uuid()));
    set_pause(&dir, true).unwrap();
    set_pause(&dir, true).unwrap();
    assert_eq!(std::fs::metadata(dir.join(PAUSE_MARKER)).unwrap().len(), 0);
    set_pause(&dir, false).unwrap();
    set_pause(&dir, false).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
