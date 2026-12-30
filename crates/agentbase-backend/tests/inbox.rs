#![cfg(unix)]
use agentbase_backend::{
    activity::{Adapter, Event, Kind, Outcome, RETENTION_MS},
    configuration,
    health::{self, Check, Severity},
    inbox::{self, Change, Decision, Duration, Group, Preferences, Quiet, Rule, State},
    inventory,
    local::Project,
    registry::Runtime,
    storage::{Store, StoreError},
};
use serde_json::json;
use std::{fs, path::Path};
use tempfile::tempdir;

fn project(home: &Path, name: &str) -> Project {
    let root = home.join(name);
    fs::create_dir_all(root.join(".codex")).unwrap();
    Project::open(home, &root).unwrap()
}

fn stream(p: &Project, id: &str, n: usize, at: u64) -> Vec<Event> {
    let mut a = Adapter::new(Runtime::Codex, p.workspace.clone()).unwrap();
    let mut events = a
        .ingest(
            &serde_json::to_vec(&json!({"type":"thread.started","thread_id":id})).unwrap(),
            at,
        )
        .unwrap();
    for i in 0..n {
        let msg = json!({"type":"item.completed","item":{"type":"command_execution","id":i.to_string(),
            "command":"sudo true","status":"completed","output":"PRIVATE_SECRET"}});
        events.extend(
            a.ingest(&serde_json::to_vec(&msg).unwrap(), at + i as u64 + 1)
                .unwrap(),
        );
    }
    events
}

fn review(group: &Group, decision: Decision) -> Change {
    Change::Review {
        id: group.id.clone(),
        stamp: group.stamp.clone(),
        decision,
    }
}

#[test]
fn group_replay_late_evidence_concurrent_review_and_scoped_exception() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let p = project(home, "one");
    let b = project(home, "two");
    let mut store = Store::open(home, &p.workspace).unwrap();
    let other = health::inspect(&b, home).unwrap();
    assert!(matches!(
        store.inbox(10, Some(&other)),
        Err(StoreError::WrongWorkspace)
    ));
    let events = stream(&p, "PRIVATE", 9, 100);
    let consent = store.set_activity_consent(true).unwrap();
    for event in events[..8].iter().rev() {
        store
            .append_events(consent, std::slice::from_ref(event), 120)
            .unwrap();
    }
    let report = store.inbox(120, None).unwrap();
    assert_eq!(report.groups.len(), 1);
    let group = &report.groups[0];
    assert_eq!(group.count, 7);
    assert_eq!(group.examples.len(), 5);
    assert_eq!(group.rule, Rule::PrivilegeRequest);
    assert_eq!(group.examples.last().unwrap().event.sequence, 8);
    let reply = store
        .update_inbox(120, None, review(group, Decision::Acknowledge {}))
        .unwrap();
    assert_eq!(reply.groups[0].review.state, State::Acknowledged);
    assert_eq!(reply.summary.open, 0);
    assert!(matches!(
        store.update_inbox(120, None, review(group, Decision::Investigate {})),
        Err(StoreError::Conflict)
    ));
    drop(store);
    let mut store = Store::open(home, &p.workspace).unwrap();
    assert_eq!(store.append_events(consent, &events[..8], 123).unwrap(), 0);
    assert_eq!(store.inbox(123, None).unwrap().summary.open, 0);
    store.append_events(consent, &events, 124).unwrap();
    let new = store.inbox(124, None).unwrap();
    assert_eq!(new.summary.open, 1);
    assert_eq!(new.groups[0].count, 9);
    assert!(matches!(
        store.update_inbox(124, None, review(&reply.groups[0], Decision::Open {})),
        Err(StoreError::Conflict)
    ));
    let state = store
        .update_inbox(124, None, review(&new.groups[0], Decision::Investigate {}))
        .unwrap();
    assert_eq!(state.groups[0].review.state, State::Investigating);
    let muted = store
        .update_inbox(
            125,
            None,
            review(
                &state.groups[0],
                Decision::Except {
                    duration: Duration::Hour,
                },
            ),
        )
        .unwrap();
    assert_eq!(muted.summary.open, 0);
    let until = muted.groups[0].review.expires_at.unwrap();
    let second = stream(&p, "PRIVATE_OTHER", 1, 126);
    store.append_events(consent, &second, 128).unwrap();
    assert_eq!(store.inbox(128, None).unwrap().summary.high, 1);
    assert_eq!(store.inbox(until - 1, None).unwrap().summary.high, 1);
    assert_eq!(store.inbox(until, None).unwrap().summary.high, 2);
    let old = store.inbox(until, None).unwrap();
    let checked = old
        .groups
        .iter()
        .find(|g| g.rule == Rule::PrivilegeRequest)
        .unwrap();
    store
        .update_inbox(until, None, review(checked, Decision::Acknowledge {}))
        .unwrap();
    let mut separate = Store::open(home, &b.workspace).unwrap();
    assert!(matches!(
        separate.update_inbox(until, None, review(checked, Decision::Open {})),
        Err(StoreError::Conflict)
    ));
    let anchor = store.activity(until).unwrap().entries[0].id;
    store.purge_activity(anchor).unwrap();
    let db = home
        .join(".skillhub/agentbase")
        .join(p.workspace.resource("storage/v1").as_str())
        .join("history.sqlite3");
    let connection = rusqlite::Connection::open(&db).unwrap();
    assert_eq!(
        connection
            .query_row("SELECT COUNT(*) FROM inbox_reviews", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
    assert!(store.inbox(until, None).unwrap().groups.is_empty());
    assert!(!String::from_utf8_lossy(&fs::read(db).unwrap()).contains("PRIVATE"));
}

#[test]
fn only_matching_historical_findings_link_to_an_execution() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let p = project(home, "fixture");
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::write(
        home.join(".claude/settings.json"),
        r#"{"API_KEY":"PRIVATE_CREDENTIAL"}"#,
    )
    .unwrap();
    let source = p.root.join(".codex/config.toml");
    fs::write(&source, "sandbox_mode='danger-full-access'\n").unwrap();
    let mut snapshot = configuration::capture(&p, home, &inventory::scan(&p).unwrap()).unwrap();
    assert!(
        snapshot
            .findings
            .as_ref()
            .unwrap()
            .iter()
            .all(|i| i.layer != agentbase_backend::settings::Layer::User)
    );
    let now = snapshot.observed_at;
    let mut store = Store::open(home, &p.workspace).unwrap();
    let consent = store.set_activity_consent(true).unwrap();
    let first = store.save(&snapshot).unwrap();
    let older = stream(&p, "first", 1, now + 1);
    store.append_events(consent, &older, now + 4).unwrap();
    fs::write(&source, "sandbox_mode='read-only'\n").unwrap();
    let current = health::inspect(&p, home).unwrap();
    snapshot = configuration::capture(&p, home, &inventory::scan(&p).unwrap()).unwrap();
    snapshot.observed_at = now + 5;
    store.save(&snapshot).unwrap();
    let later = stream(&p, "second", 1, now + 6);
    store.append_events(consent, &later, now + 8).unwrap();
    let report = store.inbox(now + 8, Some(&current)).unwrap();
    let linked: Vec<_> = report
        .groups
        .iter()
        .filter(|g| g.rule == Rule::UnrestrictedCommand)
        .collect();
    assert_eq!(linked.len(), 1);
    let link = linked[0];
    assert_eq!(link.snapshot_id, Some(first.id));
    assert_eq!(link.session.as_ref(), Some(&older[0].session.id));
    assert_eq!(
        link.issue.as_ref().unwrap().check,
        Check::UnrestrictedSandbox
    );
    assert_eq!(link.examples[0].event.snapshot_at, Some(now));
    let global = report
        .groups
        .iter()
        .find(|g| g.rule == Rule::Configuration)
        .unwrap();
    assert_eq!(global.issue.as_ref().unwrap().check, Check::Credential);
    assert!(global.session.is_none());
    assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    store
        .update_inbox(
            now + 8,
            Some(&current),
            review(link, Decision::Investigate {}),
        )
        .unwrap();
    store.purge_history(first.id).unwrap();
    let purged = store.inbox(now + 10, Some(&current)).unwrap();
    assert_eq!(purged.missing_snapshots, older.len());
    assert!(
        !purged
            .groups
            .iter()
            .any(|g| g.rule == Rule::UnrestrictedCommand)
    );
    assert!(
        store
            .inbox(now + RETENTION_MS + 10, None)
            .unwrap()
            .groups
            .is_empty()
    );
}

#[test]
fn notification_thresholds_quiet_hours_off_by_default_and_safe_on_reconnect() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let p = project(home, "PRIVATE_PROJECT");
    let mut store = Store::open(home, &p.workspace).unwrap();
    let consent = store.set_activity_consent(true).unwrap();
    let mut actions = stream(&p, "PRIVATE_SESSION", 1, 0);
    let mut end = actions[0].clone();
    end.kind = Kind::Ended;
    end.sequence = 3;
    end.received_at = 2;
    end.outcome = Outcome::Succeeded;
    actions.push(end);
    store.append_events(consent, &actions, 3).unwrap();
    let initial = store.inbox(3, None).unwrap();
    assert!(!initial.preferences.enabled);
    assert_eq!(initial.summary.notifications, 0);
    let change = |report: &inbox::Report, preferences| Change::Preferences {
        stamp: report.preference_stamp.clone(),
        preferences,
    };
    let base = Preferences {
        enabled: true,
        minimum: Severity::High,
        ..Default::default()
    };
    let on = store.update_inbox(3, None, change(&initial, base)).unwrap();
    assert_eq!(on.summary.notifications, 0); // experimental needs a separate opt-in
    let prefs = Preferences {
        experimental: true,
        milestones: true,
        ..base
    };
    let high = store.update_inbox(3, None, change(&on, prefs)).unwrap();
    assert_eq!(high.summary.notifications, 1);
    assert!(matches!(
        store.update_inbox(4, None, change(&on, prefs)),
        Err(StoreError::Conflict)
    ));
    let digest = inbox::overview(home, &p, 5).unwrap();
    assert_eq!(digest.notifications.len(), 1);
    assert!(
        !serde_json::to_string(&digest.notifications)
            .unwrap()
            .contains("PRIVATE")
    );
    store.append_events(consent, &actions, 6).unwrap();
    assert_eq!(
        inbox::overview(home, &p, 6).unwrap().notifications,
        digest.notifications
    );
    let blocked = high
        .groups
        .iter()
        .find(|g| g.rule == Rule::Completed)
        .unwrap();
    assert!(matches!(
        store.update_inbox(
            6,
            None,
            review(
                blocked,
                Decision::Except {
                    duration: Duration::Week
                }
            )
        ),
        Err(StoreError::InvalidException)
    ));
    for (start, end) in [(1, 1), (40, 1440), (2880, 0)] {
        let invalid = Preferences {
            quiet: Some(Quiet { start, end }),
            ..prefs
        };
        assert!(matches!(
            store.update_inbox(7, None, change(&high, invalid)),
            Err(StoreError::InvalidPreferences)
        ));
    }
    let midnight = Preferences {
        minimum: Severity::Low,
        quiet: Some(Quiet {
            start: 1320,
            end: 360,
        }),
        ..prefs
    };
    let quiet = store
        .update_inbox(8, None, change(&high, midnight))
        .unwrap();
    assert_eq!(quiet.summary.notifications, 0);
    for (minute, n) in [(359, 0), (360, 2), (1319, 2), (1320, 0), (1441, 0)] {
        assert_eq!(
            store
                .inbox(minute * 60_000, None)
                .unwrap()
                .summary
                .notifications,
            n
        );
    }
    let day = Preferences {
        quiet: Some(Quiet {
            start: 540,
            end: 600,
        }),
        ..midnight
    };
    store
        .update_inbox(2 * 86_400_000, None, change(&quiet, day))
        .unwrap();
    for (minute, n) in [(539, 2), (540, 0), (599, 0), (600, 2)] {
        assert_eq!(
            store
                .inbox(2 * 86_400_000 + minute * 60_000, None)
                .unwrap()
                .summary
                .notifications,
            n
        );
    }
}

#[test]
fn category_links_and_eligible_notifications_survive_the_global_display_limit() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let p = project(home, "busy");
    let mut store = Store::open(home, &p.workspace).unwrap();
    let permission = store.set_activity_consent(true).unwrap();
    let mut events = vec![];
    // 400 synthetic high-severity groups followed in rank by 30 failures,
    // one blocked task and one completed milestone.
    for i in 0..432 {
        let mut records = stream(&p, &format!("id-{i}"), 1, 10 + i);
        let event = records.last_mut().unwrap();
        if i >= 400 {
            event.context = None;
            event.outcome = match i {
                430 => Outcome::Denied,
                431 => {
                    event.kind = Kind::Ended;
                    event.tool = None;
                    event.invocation_id = None;
                    Outcome::Succeeded
                }
                _ => Outcome::Failed,
            };
        }
        events.extend(records);
    }
    store.append_events(permission, &events, 500).unwrap();
    let report = store.inbox(500, None).unwrap();
    let report = store
        .update_inbox(
            501,
            None,
            Change::Preferences {
                stamp: report.preference_stamp,
                preferences: Preferences {
                    enabled: true,
                    minimum: Severity::Low,
                    milestones: true,
                    ..Preferences::default()
                },
            },
        )
        .unwrap();
    assert_eq!(report.summary.total, 432);
    assert_eq!(report.summary.high, 400);
    assert_eq!(report.summary.notifications, 32);
    assert_eq!(report.groups.len(), inbox::MAX_GROUPS);
    assert_eq!(report.summary.omitted, 48);
    let digest = inbox::overview(home, &p, 502).unwrap();
    assert_eq!(digest.recent.len(), 42);
    assert_eq!(digest.notifications.len(), 32);
    assert_eq!(inbox::notices(home, &p, 503).unwrap(), digest.notifications);
    for (rule, count) in [
        (Rule::PrivilegeRequest, 20),
        (Rule::Failure, 20),
        (Rule::Denied, 1),
        (Rule::Completed, 1),
    ] {
        let chosen = digest
            .recent
            .iter()
            .filter(|g| g.rule == rule)
            .collect::<Vec<_>>();
        assert_eq!(chosen.len(), count);
        for brief in chosen {
            assert!(report.groups.iter().any(|g| g.id == brief.id));
        }
    }
}
