use super::*;

const OLD: Session = Session { pid: 8, start: 1 };
const NEW: Session = Session { pid: 8, start: 2 };

#[test]
fn slow_shutdown_and_backup_have_no_early_launch() {
    for (exit_at, finished_at) in [(0, 30), (25, 25), (25, 85)] {
        let book = RestartBook::default();
        let token = book.begin("a", OLD).unwrap();
        let _guard = book.claim("a", &token).unwrap();
        for seconds in 0..finished_at {
            let live = seconds < exit_at;
            assert_eq!(book.decision("a", &token, live, seconds), Decision::Wait);
            assert!(book.authorize_launch("a", Some(&token)).is_err());
        }
        book.record_exit("a", OLD, Ok(()));
        assert_eq!(
            book.decision("a", &token, false, finished_at),
            Decision::Ready
        );
        assert!(book.authorize_launch("a", Some(&token)).is_ok());
        assert!(book.authorize_launch("a", Some(&token)).is_err());
    }
}

#[test]
fn failure_crash_and_cancel_prevent_launch() {
    for msg in ["disk full", "unexpected exit"] {
        let book = RestartBook::default();
        let token = book.begin("a", OLD).unwrap();
        let _guard = book.claim("a", &token).unwrap();
        book.record_exit("a", OLD, Err(msg.into()));
        assert_eq!(
            book.decision("a", &token, false, 90),
            Decision::Failed(msg.into())
        );
        assert!(book.authorize_launch("a", Some(&token)).is_err());
    }
    let book = RestartBook::default();
    let token = book.begin("a", OLD).unwrap();
    let _guard = book.claim("a", &token).unwrap();
    book.record_exit("a", OLD, Ok(()));
    assert!(book.cancel("a", &token));
    assert_eq!(book.decision("a", &token, false, 0), Decision::Canceled);
    assert!(book.authorize_launch("a", Some(&token)).is_err());
}

#[test]
fn duplicate_and_stale_session_cannot_claim_or_launch_other_server() {
    let book = RestartBook::default();
    let a = book.begin("a", NEW).unwrap();
    let b = book.begin("b", OLD).unwrap();
    assert!(book.begin("a", NEW).is_err());
    let _guard = book.claim("a", &a).unwrap();
    let _other = book.claim("b", &b).unwrap();
    assert!(book.claim("a", &a).is_err());
    assert!(book.authorize_launch("a", None).is_err());
    assert!(!book.cancel("a", &b));
    book.record_exit("a", OLD, Ok(()));
    assert_eq!(book.decision("a", &a, false, 20), Decision::Wait);
    book.record_exit("b", OLD, Ok(()));
    assert!(book.authorize_launch("b", Some(&b)).is_ok());
    book.record_exit("a", NEW, Ok(()));
    assert!(book.authorize_launch("a", Some(&a)).is_ok());
    assert!(!book.cancel("a", &a));
}

#[test]
fn unclaimed_cancel_and_timeout_release_reservation() {
    let book = RestartBook::default();
    let token = book.begin("a", OLD).unwrap();
    assert!(book.cancel("a", &token));
    assert!(book.claim("a", &token).is_err());
    let token = book.begin("a", NEW).unwrap();
    {
        let _guard = book.claim("a", &token).unwrap();
        assert_eq!(book.decision("a", &token, true, 600), Decision::TimedOut);
    }
    assert!(book.authorize_launch("a", None).is_ok());
}
