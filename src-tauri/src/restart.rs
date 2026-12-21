//! A restart reservation belongs to one server, one session, and one request.
//! The exit worker records completion only after all shutdown effects return.
use crate::lifecycle::Session;
use std::{collections::HashMap, sync::Mutex};

#[derive(Default)]
pub(crate) struct RestartBook(Mutex<HashMap<String, Request>>);

struct Request {
    token: String,
    session: Session,
    claimed: bool,
    launching: bool,
    outcome: Option<Result<(), String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Wait,
    Ready,
    Failed(String),
    Canceled,
    TimedOut,
}

pub(crate) struct Claim<'a> {
    book: &'a RestartBook,
    id: String,
    token: String,
    pub session: Session,
}
impl Drop for Claim<'_> {
    fn drop(&mut self) {
        let mut requests = self.book.0.lock().unwrap_or_else(|e| e.into_inner());
        if requests
            .get(&self.id)
            .is_some_and(|r| r.token == self.token)
        {
            requests.remove(&self.id);
        }
    }
}

impl RestartBook {
    pub fn begin(&self, id: &str, session: Session) -> Result<String, String> {
        let mut requests = self.0.lock().map_err(|_| "Restart state busy")?;
        if requests.contains_key(id) {
            return Err("MOBS_RESTART_PENDING".into());
        }
        let token = uuid::Uuid::new_v4().to_string();
        requests.insert(
            id.into(),
            Request {
                token: token.clone(),
                session,
                claimed: false,
                launching: false,
                outcome: None,
            },
        );
        Ok(token)
    }
    pub fn claim(&self, id: &str, token: &str) -> Result<Claim<'_>, String> {
        let mut requests = self.0.lock().map_err(|_| "Restart state busy")?;
        let r = requests
            .get_mut(id)
            .filter(|r| r.token == token && !r.claimed)
            .ok_or("MOBS_RESTART_CANCELED")?;
        r.claimed = true;
        Ok(Claim {
            book: self,
            id: id.into(),
            token: token.into(),
            session: r.session,
        })
    }
    pub fn expire_unclaimed(&self, id: &str, token: &str) {
        let mut requests = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if requests
            .get(id)
            .is_some_and(|r| r.token == token && !r.claimed)
        {
            requests.remove(id);
        }
    }
    pub fn cancel(&self, id: &str, token: &str) -> bool {
        let mut requests = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if requests
            .get(id)
            .is_some_and(|r| r.token == token && !r.launching)
        {
            requests.remove(id);
            true
        } else {
            false
        }
    }
    pub fn record_exit(&self, id: &str, session: Session, outcome: Result<(), String>) {
        let mut requests = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = requests.get_mut(id).filter(|r| r.session == session) {
            r.outcome = Some(outcome);
        }
    }
    pub fn decision(&self, id: &str, token: &str, live: bool, seconds: u64) -> Decision {
        let Ok(requests) = self.0.lock() else {
            return Decision::Failed("Restart state unavailable".into());
        };
        let Some(r) = requests.get(id).filter(|r| r.token == token) else {
            return Decision::Canceled;
        };
        match &r.outcome {
            Some(Ok(())) => Decision::Ready,
            Some(Err(e)) => Decision::Failed(e.clone()),
            None if (live && seconds >= 600) || seconds >= 1800 => Decision::TimedOut,
            None => Decision::Wait,
        }
    }
    pub fn pending(&self) -> bool {
        self.0
            .lock()
            .map(|requests| !requests.is_empty())
            .unwrap_or(true)
    }
    pub fn check_manual(&self, id: &str) -> Result<(), String> {
        if self
            .0
            .lock()
            .map_err(|_| "Restart state busy")?
            .contains_key(id)
        {
            Err("MOBS_RESTART_PENDING".into())
        } else {
            Ok(())
        }
    }
    // Called with the file-operation lock held just before spawning Java.
    // Once committed to spawn, cancellation must not report success.
    pub fn authorize_launch(&self, id: &str, token: Option<&str>) -> Result<(), String> {
        let mut requests = self.0.lock().map_err(|_| "Restart state busy")?;
        match token {
            None if !requests.contains_key(id) => Ok(()),
            Some(token) => {
                let r = requests
                    .get_mut(id)
                    .filter(|r| {
                        r.token == token
                            && r.claimed
                            && !r.launching
                            && matches!(r.outcome, Some(Ok(())))
                    })
                    .ok_or("MOBS_RESTART_CANCELED")?;
                r.launching = true;
                Ok(())
            }
            _ => Err("MOBS_RESTART_PENDING".into()),
        }
    }
}

#[cfg(test)]
#[path = "restart_tests.rs"]
mod tests;
