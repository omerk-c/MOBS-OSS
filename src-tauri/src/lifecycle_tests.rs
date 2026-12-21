use super::*;
use std::sync::Barrier;
use std::thread;

#[derive(Default)]
struct FakeChild {
    code: Option<i32>,
    polls: usize,
}

fn poll(child: &mut FakeChild) -> std::io::Result<Option<ExitStatus>> {
    child.polls += 1;
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;
    Ok(child
        .code
        .map(|code| ExitStatus::from_raw((code << 8) as _)))
}

const OLD: Session = Session { pid: 73, start: 1 };
fn register(table: &Registry<FakeChild>, id: &str, session: Session, requested: bool, code: i32) {
    let mut entry = Managed::new(
        FakeChild {
            code: Some(code),
            polls: 0,
        },
        session,
        None,
    );
    if requested {
        entry.phase = Phase::Requested;
    }
    table.lock().unwrap().insert(id.to_string(), entry);
}

fn claim(table: &Registry<FakeChild>, id: &str, expected: Option<Session>) -> Exit {
    match observe(table, id, expected, poll).unwrap() {
        Observation::Exited(exit) => exit,
        _ => panic!("expected one owner"),
    }
}

#[derive(Default, Debug, PartialEq)]
struct Effects {
    reset: usize,
    notify: usize,
    backup: usize,
    report: usize,
}

fn complete(table: &Registry<FakeChild>, exit: Exit) -> Effects {
    let mut counts = Effects::default();
    exit.finish(
        table,
        || counts.reset += 1,
        || {
            counts.notify += 1;
            || {}
        },
        || counts.backup += 1,
        || counts.report += 1,
    );
    counts
}

#[test]
fn first_observer_owns_all_effects() {
    // Metrics and status are unbound. Both watchers are session-bound.
    let readers = [None, None, Some(OLD), Some(OLD)];
    for first in 0..readers.len() {
        let table = Registry::default();
        register(&table, "a", OLD, true, 0);
        let exit = claim(&table, "a", readers[first]);
        for other in readers {
            assert!(matches!(
                observe(&table, "a", other, poll),
                Ok(Observation::Gone)
            ));
        }
        assert_eq!(table.lock().unwrap()["a"].child.polls, 1);
        assert_eq!(
            complete(&table, exit),
            Effects {
                reset: 1,
                notify: 1,
                backup: 1,
                report: 0
            }
        );
        assert!(table.lock().unwrap().is_empty());
    }
}

#[test]
fn simultaneous_claim_and_crash_are_single_shot() {
    for (requested, code) in [(false, 0), (false, 1), (true, 1), (true, 0)] {
        let table = Registry::default();
        register(&table, "a", OLD, requested, code);
        let gate = Barrier::new(4);
        let results = thread::scope(|scope| {
            let (table, gate) = (&table, &gate);
            let tasks = [None, None, Some(OLD), Some(OLD)].map(|expected| {
                scope.spawn(move || {
                    gate.wait();
                    match observe(table, "a", expected, poll).unwrap() {
                        Observation::Exited(exit) => Some(complete(table, exit)),
                        Observation::Gone => None,
                        _ => panic!("fake process already exited"),
                    }
                })
            });
            tasks
                .into_iter()
                .filter_map(|t| t.join().unwrap())
                .collect::<Vec<_>>()
        });
        let clean = requested && code == 0;
        assert_eq!(
            results,
            [Effects {
                reset: 1,
                notify: 1,
                backup: clean as usize,
                report: (!clean) as usize
            }]
        );
        assert!(table.lock().unwrap().is_empty());
    }
}

#[test]
fn stale_watchers_timeout_and_cleanup_cannot_touch_replacement_even_on_pid_reuse() {
    for pid in [OLD.pid, OLD.pid + 1] {
        let table = Registry::default();
        register(&table, "a", OLD, true, 0);
        let exit = claim(&table, "a", Some(OLD));
        let new = Session { pid, start: 8 };
        register(&table, "a", new, true, 0); // force replacement despite the normal barrier
        expire_stop(&table, "a", OLD);
        assert!(matches!(
            observe(&table, "a", Some(OLD), poll),
            Ok(Observation::Gone)
        ));
        assert_eq!(complete(&table, exit), Effects::default());
        let entries = table.lock().unwrap();
        assert_eq!(entries["a"].session, new);
        assert_eq!(entries["a"].phase, Phase::Requested);
        assert_eq!(entries["a"].child.polls, 0);
    }
}

#[test]
fn backup_failure_releases_only_its_session_and_does_not_block_other_server() {
    let table = Registry::default();
    register(&table, "a", OLD, true, 0);
    register(&table, "b", Session { pid: 91, start: 2 }, true, 0);
    thread::scope(|scope| {
        let (started, wait_for_start) = std::sync::mpsc::sync_channel(0);
        let (resume, wait_for_resume) = std::sync::mpsc::sync_channel(0);
        let registry = &table;
        let worker = scope.spawn(move || {
            let table = registry;
            let exit = claim(&table, "a", Some(OLD));
            exit.finish(
                &table,
                || {},
                || || {},
                || {
                    assert!(table.try_lock().is_ok());
                    started.send(()).unwrap();
                    wait_for_resume.recv().unwrap();
                    Err::<(), _>("disk full")
                },
                || panic!("expected stop"),
            );
        });
        wait_for_start.recv().unwrap();
        assert!(ensure_idle(&table, "a").is_err());
        {
            let entries = table.lock().unwrap();
            assert!(!entries["a"].allows_backup(None));
            assert!(!entries["a"].allows_backup(Some(Session { pid: 73, start: 2 })));
            assert!(entries["a"].allows_backup(Some(OLD)));
        }
        let other = claim(&table, "b", None);
        assert_eq!(complete(&table, other).backup, 1);
        resume.send(()).unwrap();
        worker.join().unwrap();
    });
    assert!(ensure_idle(&table, "a").is_ok());
    assert!(table.lock().unwrap().is_empty());
}

#[test]
fn stop_write_acknowledgement_precedes_exit_and_error_does_not_stick() {
    for written in [true, false] {
        let table = Registry::default();
        register(&table, "a", OLD, false, 0);
        table.lock().unwrap().get_mut("a").unwrap().phase = Phase::WritingStop;
        assert!(matches!(
            observe(&table, "a", None, poll),
            Ok(Observation::Live(OLD))
        ));
        acknowledge_stop(&table, "a", OLD, written);
        let result = complete(&table, claim(&table, "a", None));
        assert_eq!(result.backup, written as usize);
        assert_eq!(result.report, (!written) as usize);
    }
}

#[test]
fn transient_wait_error_preserves_request_and_timeout_cannot_clear_an_exit_claim() {
    let table = Registry::default();
    register(&table, "a", OLD, true, 0);
    assert!(observe(&table, "a", None, |_| Err(
        std::io::ErrorKind::Interrupted.into()
    ))
    .is_err());
    let exit = claim(&table, "a", None);
    expire_stop(&table, "a", OLD);
    assert_eq!(complete(&table, exit).backup, 1);
    register(&table, "a", OLD, true, 0);
    expire_stop(&table, "a", OLD);
    assert_eq!(table.lock().unwrap()["a"].phase, Phase::Running);
}

#[test]
fn release_revalidates_ownership_after_slow_effects() {
    let table = Registry::default();
    register(&table, "a", OLD, true, 0);
    let new = Session {
        pid: OLD.pid,
        start: 999,
    };
    let exit = claim(&table, "a", None);
    exit.finish(
        &table,
        || {},
        || {
            || {
                assert!(ensure_idle(&table, "a").is_err());
                register(&table, "a", new, true, 0);
            }
        },
        || {},
        || panic!("expected stop"),
    );
    assert_eq!(table.lock().unwrap()["a"].session, new);
    assert_eq!(complete(&table, claim(&table, "a", Some(new))).backup, 1);
}

#[test]
fn restart_waits_for_real_registry_release_and_backup_outcome() {
    use crate::restart::{Decision, RestartBook};
    for success in [true, false] {
        let table = Registry::default();
        let book = RestartBook::default();
        register(&table, "a", OLD, true, 0);
        let token = book.begin("a", OLD).unwrap();
        let _claim = book.claim("a", &token).unwrap();
        let exit = claim(&table, "a", Some(OLD));
        let outcome = std::cell::RefCell::new(Ok(()));
        exit.finish(
            &table,
            || {},
            || {
                || {
                    assert!(ensure_idle(&table, "a").is_err());
                    assert_eq!(book.decision("a", &token, false, 95), Decision::Wait);
                }
            },
            || {
                assert!(ensure_idle(&table, "a").is_err());
                assert!(book.authorize_launch("a", Some(&token)).is_err());
                if !success {
                    *outcome.borrow_mut() = Err("disk full".into());
                }
            },
            || panic!("expected clean stop"),
        );
        assert!(ensure_idle(&table, "a").is_ok());
        book.record_exit("a", OLD, outcome.into_inner());
        assert_eq!(
            book.decision("a", &token, false, 95),
            if success {
                Decision::Ready
            } else {
                Decision::Failed("disk full".into())
            }
        );
        assert_eq!(book.authorize_launch("a", Some(&token)).is_ok(), success);
    }
}
