//! Pernix HTTP API: server, auth, SSE, embedded SPA.

// Graph edges fixed by design.md; used by later specs.
use pernix_engine as _;
use pernix_model as _;

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-api");
    }
}
