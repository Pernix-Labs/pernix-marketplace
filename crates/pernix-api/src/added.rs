//! Added listeners (listen-addresses C5): one per configured address on the loopback port (D1),
//! same router (D2). `pass` is the only code that binds or unbinds (DD3).

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use axum::Router;
use pernix_engine::listen::{is_tailscale, refused, tailscale_iface};
use pernix_model::wire::{ListenAddr, ListenCandidate, ListenEntry, ListenState, UiState};
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;

use crate::listen::{Capped, ConnInfo, Limits, Listener, serve_tcp};
use crate::netif::{Iface, Net};
use crate::routes::{App, Conn, with_core};

/// Interface poll period (R2.3, R2.4).
pub const EVERY: Duration = Duration::from_secs(10);

/// The set of added listeners and its poll task.
pub struct Listen {
    net: Arc<dyn Net>,
    every: Duration,
    kick: Notify,
    router: OnceLock<Router<Conn>>,
    inner: tokio::sync::Mutex<Inner>,
    /// Entries as of the last pass, for `/api/system` and pairing.
    snap: Mutex<Vec<ListenEntry>>,
    passes: AtomicU64,
    /// One permit pool for every added listener (review F1), and one for every non-Tailscale
    /// listener (security review 3 F1).
    capped: Capped,
}

impl std::fmt::Debug for Listen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Listen(..)")
    }
}

#[derive(Default)]
struct Inner {
    slots: Vec<Slot>,
    /// Enumeration buffer, reused across passes (DD5).
    ifaces: Vec<Iface>,
    /// Enumeration failing: logged once per streak.
    failing: bool,
    /// Exists only while the list is non-empty (DD5).
    poll: Option<JoinHandle<()>>,
}

struct Slot {
    want: ListenAddr,
    state: ListenState,
    iface: Option<Box<str>>,
    /// Index of the bound Tailscale interface, 0 when not bound to one (foreman #139 F1).
    ix: u32,
    /// Last seen on a Tailscale-named interface (RL14 ruling).
    tailscale: bool,
    run: Option<Run>,
}

struct Run {
    accept: JoinHandle<()>,
    shut: watch::Sender<bool>,
}

impl Run {
    /// Stops accepting, then closes every connection on the address (R1.2).
    fn close(self) {
        self.accept.abort();
        self.shut.send_replace(true);
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Tailscale: a Tailscale range held only by Tailscale-named interfaces (RL14 ruling); `false`
/// when no interface holds `ip`. One rule for add, bind and display.
fn tailscale(ifaces: &[Iface], ip: IpAddr) -> bool {
    let mut on = ifaces.iter().filter(|i| i.ip == ip).peekable();
    is_tailscale(ip) && on.peek().is_some() && on.all(|i| tailscale_iface(&i.name))
}

/// Interface name, plus ` Tailscale` when `tailscale` (D5).
fn label(name: &str, tailscale: bool) -> Box<str> {
    if tailscale {
        format!("{name} Tailscale").into()
    } else {
        name.into()
    }
}

fn state_of(e: &std::io::Error) -> ListenState {
    match crate::ui_state(e) {
        UiState::AddrInUse => ListenState::AddrInUse,
        UiState::PermissionDenied => ListenState::PermissionDenied,
        UiState::Ok | UiState::BindFailed => ListenState::BindFailed,
    }
}

impl Listen {
    pub fn new(net: Arc<dyn Net>, every: Duration, limits: Limits) -> Listen {
        Listen {
            net,
            every,
            kick: Notify::new(),
            router: OnceLock::new(),
            inner: tokio::sync::Mutex::new(Inner::default()),
            snap: Mutex::new(Vec::new()),
            passes: AtomicU64::new(0),
            capped: Capped {
                permits: Arc::new(tokio::sync::Semaphore::new(limits.conns)),
                lan: Some(Arc::new(tokio::sync::Semaphore::new(limits.non_tailscale))),
                header_read: limits.header_read,
            },
        }
    }

    /// Binds the stored list before the daemon reports ready (R2.1).
    pub async fn start(app: &Arc<App>, router: Router<Conn>) {
        let _ = app.listen.router.set(router);
        app.listen.sync(app).await;
    }

    /// Makes the set match the core's stored list, then runs one pass; returns the entries.
    /// Reads the list under the set's lock, so concurrent writes apply in order.
    pub async fn sync(&self, app: &Arc<App>) -> Vec<ListenEntry> {
        let mut g = self.inner.lock().await;
        let Ok(want) = with_core(app, |core, _| Ok(core.listen_addrs().to_vec())).await else {
            return self.view();
        };
        let mut old = std::mem::take(&mut g.slots);
        for w in &want {
            let slot = match old.iter().position(|s| s.want.addr == w.addr) {
                Some(i) => old.swap_remove(i),
                None => Slot {
                    want: *w,
                    state: ListenState::Absent,
                    iface: None,
                    ix: 0,
                    tailscale: false,
                    run: None,
                },
            };
            g.slots.push(Slot { want: *w, ..slot });
        }
        for s in old {
            if let Some(r) = s.run {
                r.close();
            }
        }
        if g.slots.is_empty() {
            if let Some(p) = g.poll.take() {
                p.abort();
            }
        } else if g.poll.is_none() {
            g.poll = Some(tokio::spawn(poll(Arc::clone(app))));
        }
        self.pass_locked(&mut g, app);
        self.view()
    }

    async fn pass(&self, app: &Arc<App>) {
        let mut g = self.inner.lock().await;
        self.pass_locked(&mut g, app);
    }

    /// Enumerate, close vanished addresses, bind present non-serving ones (DD4). Never fails:
    /// every failure is a state (NFR Reliability).
    fn pass_locked(&self, g: &mut Inner, app: &Arc<App>) {
        if !g.slots.is_empty() {
            g.ifaces.clear();
            let Inner {
                slots,
                ifaces,
                failing,
                ..
            } = g;
            match self.net.addrs(ifaces) {
                Err(e) => {
                    // States kept, retried next pass (Error Handling 5).
                    if !std::mem::replace(failing, true) {
                        eprintln!("pernixd: listen: interface list failed: {e}");
                    }
                }
                Ok(()) => {
                    *failing = false;
                    for s in slots.iter_mut() {
                        self.place(s, ifaces, app);
                    }
                }
            }
        }
        *lock(&self.snap) = g.slots.iter().map(|s| entry(s, app.ui_port)).collect();
        self.passes.fetch_add(1, Ordering::Release);
    }

    fn place(&self, s: &mut Slot, ifaces: &[Iface], app: &Arc<App>) {
        let ip = s.want.addr;
        let Some(i) = ifaces.iter().find(|i| i.ip == ip) else {
            // R2.4: the address left its interface: close it, keep the entry.
            if let Some(r) = s.run.take() {
                r.close();
            }
            s.state = ListenState::Absent;
            return;
        };
        s.tailscale = tailscale(ifaces, ip);
        let iface = Some(label(&i.name, s.tailscale));
        // A Tailscale restart recreates utunN under a new index: the old bind is dead.
        let ix = if s.tailscale {
            self.net.index(&i.name)
        } else {
            0
        };
        // Pool and interface bind follow the interface at bind time: a move rebinds.
        if (s.iface != iface || s.ix != ix)
            && let Some(r) = s.run.take()
        {
            r.close();
        }
        s.iface = iface;
        s.ix = ix;
        // RL15 at bind time: plain HTTP off Tailscale needs the stored permission (re-review F1).
        if !s.want.allow_unencrypted && !s.tailscale {
            if let Some(r) = s.run.take() {
                r.close();
            }
            s.state = ListenState::NotTailscale;
            return;
        }
        if s.run.is_some() {
            return;
        }
        let Some(router) = self.router.get().filter(|_| app.ui_port != 0) else {
            // DD12: never a random port.
            s.state = ListenState::BindFailed;
            return;
        };
        let bound = self
            .net
            .bind(
                SocketAddr::new(ip, app.ui_port),
                s.tailscale.then_some(&*i.name),
            )
            .and_then(tokio::net::TcpListener::from_std);
        match bound {
            Ok(l) => {
                let mut capped = self.capped.clone();
                if s.tailscale {
                    capped.lan = None;
                }
                s.run = Some(open(app, router, l, ip, capped));
                s.state = ListenState::Serving;
            }
            Err(e) => s.state = state_of(&e),
        }
    }

    /// Entries as of the last pass.
    pub fn view(&self) -> Vec<ListenEntry> {
        lock(&self.snap).clone()
    }

    /// `ip` is configured and serving now (R4.3).
    pub fn serving(&self, ip: IpAddr) -> bool {
        let text = ip.to_string();
        lock(&self.snap)
            .iter()
            .any(|e| *e.addr == *text && e.state == ListenState::Serving)
    }

    /// Interface addresses one could add: not refused, not configured; by name then address.
    pub fn candidates(&self, have: &[ListenAddr]) -> Vec<ListenCandidate> {
        let mut v = Vec::new();
        if self.net.addrs(&mut v).is_err() {
            return Vec::new();
        }
        let all = v.clone();
        v.retain(|i| refused(i.ip).is_none() && !have.iter().any(|h| h.addr == i.ip));
        v.sort_by(|a, b| (&a.name, a.ip).cmp(&(&b.name, b.ip)));
        v.dedup();
        v.into_iter()
            .map(|i| {
                let ts = tailscale(&all, i.ip);
                ListenCandidate {
                    addr: i.ip.to_string().into(),
                    iface: label(&i.name, ts),
                    tailscale: ts,
                }
            })
            .collect()
    }

    /// `addr` is Tailscale now, as `tailscale` decides (RL14 ruling); `false` when `addr` does
    /// not parse or enumeration fails.
    pub fn on_tailscale(&self, addr: &str) -> bool {
        let Ok(ip) = addr.parse::<IpAddr>() else {
            return false;
        };
        let mut v = Vec::new();
        self.net.addrs(&mut v).is_ok() && tailscale(&v, ip)
    }

    /// Test seam: the poll task runs a pass now.
    pub fn kick(&self) {
        self.kick.notify_one();
    }

    /// Passes run so far (test seam for `Running::listen_kick`).
    pub fn passes(&self) -> u64 {
        self.passes.load(Ordering::Acquire)
    }

    /// Shutdown: stops the poll task and closes every added listener and its connections.
    pub async fn stop_all(&self) {
        let mut g = self.inner.lock().await;
        if let Some(p) = g.poll.take() {
            p.abort();
        }
        for s in &mut g.slots {
            if let Some(r) = s.run.take() {
                r.close();
            }
        }
    }
}

fn entry(s: &Slot, port: u16) -> ListenEntry {
    let ip = s.want.addr;
    ListenEntry {
        addr: ip.to_string().into(),
        url: format!("http://{}", SocketAddr::new(ip, port)).into(),
        iface: s.iface.clone(),
        tailscale: s.tailscale,
        allow_unencrypted: s.want.allow_unencrypted,
        state: s.state,
    }
}

/// Accept loop for one address; its connections carry `added: Some(ip)`.
fn open(
    app: &Arc<App>,
    router: &Router<Conn>,
    l: tokio::net::TcpListener,
    ip: IpAddr,
    capped: Capped,
) -> Run {
    let (shut, rx) = watch::channel(false);
    let info = ConnInfo {
        listener: Listener::Ui,
        peer: None,
        added: Some(ip),
    };
    let (app, router) = (Arc::clone(app), router.clone());
    let accept = tokio::spawn(async move {
        let _ = serve_tcp(l, info, Some(rx), Some(capped), move |info| {
            router.clone().with_state(Conn {
                app: Arc::clone(&app),
                info,
            })
        })
        .await;
    });
    Run { accept, shut }
}

/// Retries and vanish checks every `every`, or now on `kick` (R2.3, R2.4).
async fn poll(app: Arc<App>) {
    let l = &app.listen;
    loop {
        tokio::select! {
            () = tokio::time::sleep(l.every) => {}
            () = l.kick.notified() => {}
        }
        l.pass(&app).await;
    }
}
