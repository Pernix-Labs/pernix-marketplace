//! The doorbell lane (watch-doorbell DB1, DB9, DB10, DA2): one due ring at a time from
//! `Core::bell_job`, sent on the `pernix-bell` thread off the core lock, folded back with
//! `Core::fold_bell`. The only caller of `bell_job` and of `pernix_orca::bell::ring` (C4).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pernix_engine::core::BellDone;
use pernix_engine::pernix_orca::Config;
use pernix_engine::pernix_orca::bell::{self, Code, Outcome, Ring};
use pernix_engine::{Clock, Core};
use pernix_model::Millis;
use tokio::sync::oneshot;

use crate::{pool, sleep_or_never};

/// Lane restart delay after a panic: 1 s doubling to 60 s, reset after a completed ring (DA2).
const FIRST: Duration = Duration::from_secs(1);
const CAP: Duration = Duration::from_secs(60);
/// A due time past and the last job empty: ask again after this, never sleep unbounded (B1).
const RETRY: Duration = Duration::from_secs(1);
/// At most one stuck-lane log line per reason per this many ms of the lane clock (B1).
const QUIET_MS: i64 = 60_000;

/// One ring for the thread: the ring, the cwd-guard roots, where the outcome goes.
type Job = (Ring, Vec<Box<str>>, oneshot::Sender<Outcome>);

/// The production ring: a doorbell `Cli` over the Orca config, owned by the `pernix-bell` thread.
pub fn orca_ring(cfg: &Config) -> impl FnMut(&Ring, &[&str]) -> Outcome + Send + 'static {
    let mut cli = bell::cli(cfg);
    move |r, roots| bell::ring(&mut cli, r, roots)
}

/// Runs until aborted (with `serve`): wait for the earliest due time or a wake, take one job,
/// ring it on the thread, await the outcome, fold it. One job in flight at a time.
pub async fn lane<F>(core: Arc<Mutex<Core>>, clock: Arc<dyn Clock>, ring: F)
where
    F: FnMut(&Ring, &[&str]) -> Outcome + Send + 'static,
{
    let ring = Arc::new(Mutex::new(ring));
    let mut backoff = Backoff(FIRST);
    let wake = loop {
        match pool(&core, |c| c.bell_wake()).await {
            Some(w) => break w,
            None => backoff.fail(&core).await,
        }
    };
    let mut thread: Option<Sender<Job>> = None;
    // When the last job came back empty, and why (`Watch::bell_idle`).
    let mut empty_at = None;
    let mut why = ("other", None);
    let mut quiet = Quiet::default();
    loop {
        let now = clock.now();
        let Some(due) = pool(&core, |c| c.bell_due()).await else {
            backoff.fail(&core).await;
            continue;
        };
        let wait = wait(due, now, empty_at);
        if wait == Some(RETRY) && due.is_some_and(|d| d <= now) && quiet.ok(why.0, now) {
            let w = why.1.map(|w| format!(" w{w}")).unwrap_or_default();
            eprintln!(
                "pernixd: doorbell: ring due but none taken ({}){w}; retry in 1 s",
                why.0
            );
        }
        if wait != Some(Duration::ZERO) {
            tokio::select! {
                () = sleep_or_never(wait) => {}
                () = wake.notified() => {}
            }
        }
        let now = clock.now();
        let job = match pool(&core, move |c| {
            c.bell_job(now).ok_or_else(|| c.watch().bell_idle())
        })
        .await
        {
            None => {
                backoff.fail(&core).await;
                continue;
            }
            Some(Err(idle)) => {
                (empty_at, why) = (Some(now), idle);
                continue;
            }
            Some(Ok(j)) => j,
        };
        empty_at = None;
        let (w, since, to) = (job.w, job.since, job.ring.to.clone());
        let roots = job.roots().into_iter().map(Box::from).collect();
        let tx = thread.get_or_insert_with(|| spawn(&ring));
        let (done, out) = oneshot::channel();
        let out = match tx.send((job.ring, roots, done)) {
            Ok(()) => out.await.ok(),
            Err(_) => None,
        };
        let Some(out) = out else {
            // The thread is gone: respawn it on the next job, after the backoff.
            thread = None;
            backoff.fail(&core).await;
            continue;
        };
        let now = clock.now();
        if pool(&core, move |c| {
            c.fold_bell(BellDone { w, since, to, out }, now)
        })
        .await
        .is_none()
        {
            backoff.fail(&core).await;
            continue;
        }
        backoff.0 = FIRST;
    }
}

/// How long the lane sleeps before its next job; `None` = until a wake, only with no due time.
/// A due time already past when a job came back empty asks again after `RETRY`: no busy loop,
/// and no ring left owed if a wake is missed (B1).
fn wait(due: Option<Millis>, now: Millis, empty_at: Option<Millis>) -> Option<Duration> {
    match due {
        Some(d) if d > now => Some(Duration::from_millis(
            u64::try_from(d.0 - now.0).unwrap_or(0),
        )),
        Some(d) if empty_at.is_none_or(|t| d > t) => Some(Duration::ZERO),
        Some(_) => Some(RETRY),
        None => None,
    }
}

/// Last stuck-lane log time per reason (B1).
#[derive(Default)]
struct Quiet(Vec<(&'static str, Millis)>);

impl Quiet {
    /// Whether to log `why` at `now`: its first time, or `QUIET_MS` after its last line.
    fn ok(&mut self, why: &'static str, now: Millis) -> bool {
        match self.0.iter_mut().find(|e| e.0 == why) {
            Some(e) if now.0.saturating_sub(e.1.0) < QUIET_MS => false,
            Some(e) => {
                e.1 = now;
                true
            }
            None => {
                self.0.push((why, now));
                true
            }
        }
    }
}

/// The `pernix-bell` thread: runs `ring` per job; a panicking ring answers `Failed(panic)` and
/// the thread lives on. Ends when the lane drops its sender. A failed spawn yields a closed
/// sender, which the lane treats as a gone thread.
fn spawn<F>(ring: &Arc<Mutex<F>>) -> Sender<Job>
where
    F: FnMut(&Ring, &[&str]) -> Outcome + Send + 'static,
{
    let (tx, rx) = std::sync::mpsc::channel::<Job>();
    let ring = Arc::clone(ring);
    let _ = std::thread::Builder::new()
        .name("pernix-bell".into())
        .spawn(move || {
            for (r, roots, done) in rx {
                let roots: Vec<&str> = roots.iter().map(|s| &**s).collect();
                let mut f = ring.lock().unwrap_or_else(PoisonError::into_inner);
                let out =
                    catch_unwind(AssertUnwindSafe(|| (*f)(&r, &roots))).unwrap_or_else(|_| {
                        eprintln!("pernixd: doorbell ring panicked");
                        Outcome::Failed(Code::Panic)
                    });
                drop(f);
                if done.send(out).is_err() {
                    break;
                }
            }
        });
    tx
}

/// Lane restart delay (DA2).
struct Backoff(Duration);

impl Backoff {
    /// The delay to wait now; the next one doubles, capped at 60 s.
    fn step(&mut self) -> Duration {
        let d = self.0;
        self.0 = (d * 2).min(CAP);
        d
    }

    /// A lane step panicked or the thread is gone: one log line, clear `inflight`, wait.
    async fn fail(&mut self, core: &Arc<Mutex<Core>>) {
        let d = self.step();
        eprintln!(
            "pernixd: doorbell lane panicked; retry in {} s",
            d.as_secs()
        );
        pool(core, Core::bell_recover).await;
        tokio::time::sleep(d).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pernix_engine::pernix_orca::bell::Mailbox;

    fn ring(n: u32) -> Ring {
        Ring {
            to: Mailbox::term("term_0").expect("mailbox"),
            events: n,
        }
    }

    fn send(tx: &Sender<Job>, n: u32) -> Outcome {
        let (done, out) = oneshot::channel();
        tx.send((ring(n), vec!["/r".into()], done))
            .expect("thread alive");
        out.blocking_recv().expect("outcome")
    }

    #[test]
    fn lane_survives_ring_panic() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        let f = Arc::new(Mutex::new(move |r: &Ring, roots: &[&str]| {
            assert_ne!(r.events, 1, "injected ring panic");
            log.lock().unwrap().push((r.events, roots.join(",")));
            Outcome::Accepted
        }));
        let tx = spawn(&f);
        assert_eq!(send(&tx, 1), Outcome::Failed(Code::Panic));
        // Same thread, next job sent.
        assert_eq!(send(&tx, 2), Outcome::Accepted);
        assert_eq!(*seen.lock().unwrap(), [(2, "/r".to_owned())]);
    }

    #[test]
    fn due_passed_after_empty_job_rings() {
        let t = |ms| Millis(ms);
        // Woken early at 1 000 for a ring due at 2 000; the clock passes 2 000 before the lane
        // reads the due again: ring now, not wait for a wake that may never come.
        assert_eq!(
            wait(Some(t(2_000)), t(2_500), Some(t(1_000))),
            Some(Duration::ZERO)
        );
        // Due was already past at the empty job: ask again in 1 s, never sleep unbounded while
        // a ring is owed (B1); no busy loop either.
        assert_eq!(
            wait(Some(t(2_000)), t(2_500), Some(t(2_000))),
            Some(Duration::from_secs(1))
        );
        assert_eq!(wait(Some(t(2_000)), t(2_500), None), Some(Duration::ZERO));
        assert_eq!(
            wait(Some(t(2_000)), t(500), Some(t(400))),
            Some(Duration::from_millis(1_500))
        );
        assert_eq!(wait(None, t(500), None), None);
    }

    #[test]
    fn stuck_log_once_per_reason_per_minute() {
        let mut q = Quiet::default();
        let got: Vec<bool> = [
            ("spacing", 0),
            ("spacing", 59_999),
            ("other", 1),
            ("spacing", 60_000),
        ]
        .into_iter()
        .map(|(why, at)| q.ok(why, Millis(at)))
        .collect();
        assert_eq!(got, [true, false, true, true]);
    }

    #[tokio::test(start_paused = true)]
    async fn backoff_capped_at_60s() {
        let mut b = Backoff(FIRST);
        let mut waits = Vec::new();
        for _ in 0..9 {
            let t0 = tokio::time::Instant::now();
            tokio::time::sleep(b.step()).await;
            waits.push(t0.elapsed().as_secs());
        }
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
        b.0 = FIRST;
        assert_eq!(b.step(), FIRST);
    }
}
