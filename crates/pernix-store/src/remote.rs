//! Fetch and push jobs, results, stderr classification, URL owner, push policy (R10, R11, D15).
//! Implemented by task 9.

/// A fetch that runs without borrowing `Repo` (D2).
#[derive(Debug)]
pub struct FetchJob {}

impl FetchJob {
    pub fn run(&self) -> FetchResult {
        todo!("task 9")
    }
}

/// A push that runs without borrowing `Repo` (D2).
#[derive(Debug)]
pub struct PushJob {}

impl PushJob {
    pub fn run(&self) -> PushResult {
        todo!("task 9")
    }
}

/// What `FetchJob::run` saw; folded back by `Repo::merge_fetched`.
#[derive(Debug)]
pub struct FetchResult {}

/// What `PushJob::run` saw; folded back by `Repo::record_push`.
#[derive(Debug)]
pub struct PushResult {}

/// The `origin` remote as the policy sees it.
#[derive(Clone, Copy, Debug)]
pub struct RemoteInfo<'a> {
    pub url: &'a str,
    /// Lowercase host, `None` when the URL form is unknown.
    pub host: Option<&'a str>,
    /// Repo owner from the URL path.
    pub owner: Option<&'a str>,
    /// The clone's `pernix.user`.
    pub login: &'a str,
    /// Local git config `pernix.push`.
    pub push_flag: bool,
}

/// Decides whether the store pushes to a remote (R11.2, D15).
pub trait PushPolicy {
    fn allows(&self, r: &RemoteInfo<'_>) -> bool;
}

/// `pernix.push == true`, or a GitHub remote whose owner is the login (DC2).
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultPolicy;

impl PushPolicy for DefaultPolicy {
    fn allows(&self, _r: &RemoteInfo<'_>) -> bool {
        todo!("task 9")
    }
}
