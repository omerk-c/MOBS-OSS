//! The registry owns a session through its last shutdown effect. Only short
//! state transitions and nonblocking try_wait calls run under its mutex.
use std::{
    collections::HashMap,
    process::{Child, ChildStdin, ExitStatus},
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Session {
    pub pid: u32,
    // Reserved from console_sequence even when Java produces no output.
    pub start: u64,
}

#[derive(Debug, PartialEq, Eq)]
enum Phase {
    Running,
    WritingStop,
    Requested,
    Finalizing,
}

pub(crate) type Registry<C = Child> = Mutex<HashMap<String, Managed<C>>>;

pub(crate) struct Managed<C = Child> {
    child: C,
    pub session: Session,
    phase: Phase,
    input: Option<Arc<Mutex<ChildStdin>>>,
}

impl<C> Managed<C> {
    pub fn new(child: C, session: Session, input: Option<ChildStdin>) -> Self {
        Self {
            child,
            session,
            phase: Phase::Running,
            input: input.map(|pipe| Arc::new(Mutex::new(pipe))),
        }
    }

    pub fn allows_backup(&self, owner: Option<Session>) -> bool {
        self.phase == Phase::Finalizing && owner == Some(self.session)
    }
}

impl Managed {
    pub fn restartable(&mut self) -> Result<bool, String> {
        Ok(self.phase != Phase::Finalizing
            && self.phase != Phase::WritingStop
            && self.try_wait().map_err(|e| e.to_string())?.is_none())
    }

    // Read-only consumers can inspect status. Child::try_wait caches the result.
    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
}

pub(crate) fn ensure_idle<C>(table: &Registry<C>, id: &str) -> Result<(), String> {
    if let Some(entry) = table.lock().map_err(|_| "Process lock failed")?.get(id) {
        return Err(match entry.phase {
            Phase::Running => "Sunucu zaten çalışıyor",
            _ => "Server stop/automatic backup is still pending",
        }
        .into());
    }
    Ok(())
}

pub(crate) enum Observation {
    Live(Session),
    Gone,
    Exited(Exit),
}

// Deliberately not Clone. Exactly one observer receives the right to finalize.
pub(crate) struct Exit {
    id: String,
    pub session: Session,
    pub status: ExitStatus,
    pub unexpected: bool,
}

pub(crate) fn observe<C>(
    table: &Registry<C>,
    id: &str,
    expected: Option<Session>,
    poll: impl FnOnce(&mut C) -> std::io::Result<Option<ExitStatus>>,
) -> Result<Observation, String> {
    let mut entries = table.lock().map_err(|_| "Process lock failed")?;
    let Some(entry) = entries.get_mut(id) else {
        return Ok(Observation::Gone);
    };
    if expected.is_some_and(|owner| owner != entry.session) || entry.phase == Phase::Finalizing {
        return Ok(Observation::Gone);
    }
    // A successful stop can cause an exit before write_all returns.
    if entry.phase == Phase::WritingStop {
        return Ok(Observation::Live(entry.session));
    }
    let Some(status) = poll(&mut entry.child).map_err(|e| e.to_string())? else {
        return Ok(Observation::Live(entry.session));
    };
    let unexpected = entry.phase != Phase::Requested || !status.success();
    entry.phase = Phase::Finalizing;
    Ok(Observation::Exited(Exit {
        id: id.into(),
        session: entry.session,
        status,
        unexpected,
    }))
}

struct Release<'a, C>(&'a Registry<C>, &'a Exit);

impl<C> Drop for Release<'_, C> {
    fn drop(&mut self) {
        let Self(table, exit) = self;
        let mut entries = table.lock().unwrap_or_else(|e| e.into_inner());
        if entries
            .get(&exit.id)
            .is_some_and(|p| p.allows_backup(Some(exit.session)))
        {
            entries.remove(&exit.id);
        }
    }
}

impl Exit {
    pub fn finish<C, R, Wait: FnOnce()>(
        self,
        table: &Registry<C>,
        reset: impl FnOnce(),
        notify: impl FnOnce() -> Wait,
        backup: impl FnOnce() -> R,
        report: impl FnOnce(),
    ) {
        let owned = table
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&self.id)
            .is_some_and(|p| p.allows_backup(Some(self.session)));
        if !owned {
            return;
        }
        let _release = Release(table, &self);
        reset();
        let wait = notify();
        if self.unexpected {
            report();
        } else {
            let _ = backup();
        }
        wait();
    }
}

fn acknowledge_stop<C>(table: &Registry<C>, id: &str, session: Session, written: bool) {
    let mut entries = table.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = entries.get_mut(id) {
        if p.session == session && p.phase == Phase::WritingStop {
            p.phase = if written {
                Phase::Requested
            } else {
                Phase::Running
            };
        }
    }
}

pub(crate) fn expire_stop<C>(table: &Registry<C>, id: &str, session: Session) {
    let mut entries = table.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = entries.get_mut(id) {
        if p.session == session && p.phase == Phase::Requested {
            p.phase = Phase::Running;
        }
    }
}

// Serialize writes on this pipe only. Never wait for a pipe while holding
// the registry. Recheck identity after waiting, including for reused PIDs.
pub(crate) fn with_input(
    table: &Registry,
    id: &str,
    stopping: bool,
    write: impl FnOnce(&mut ChildStdin, Session) -> Result<(), String>,
) -> Result<Option<Session>, String> {
    with_owned_input(table, id, None, stopping, write)
}

pub(crate) fn with_owned_input(
    table: &Registry,
    id: &str,
    expected: Option<Session>,
    stopping: bool,
    write: impl FnOnce(&mut ChildStdin, Session) -> Result<(), String>,
) -> Result<Option<Session>, String> {
    let (session, input) = {
        let entries = table.lock().map_err(|_| "Process lock failed")?;
        let p = entries
            .get(id)
            .filter(|p| expected.is_none_or(|s| s == p.session))
            .ok_or("Server is not running")?;
        (
            p.session,
            p.input.clone().ok_or("Minecraft console is unavailable")?,
        )
    };
    let mut stdin = input.lock().map_err(|_| "Console unavailable")?;
    {
        let mut entries = table.lock().map_err(|_| "Process lock failed")?;
        let p = entries.get_mut(id).ok_or("Server is not running")?;
        if p.session != session
            || p.phase == Phase::Finalizing
            || p.try_wait().map_err(|e| e.to_string())?.is_some()
        {
            return Err("Server is not running".into());
        }
        if stopping {
            if p.phase == Phase::Requested {
                return Ok(None);
            }
            p.phase = Phase::WritingStop;
        }
    }
    let result = write(&mut stdin, session);
    if stopping {
        acknowledge_stop(table, id, session, result.is_ok());
    }
    result.map(|_| stopping.then_some(session))
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;
