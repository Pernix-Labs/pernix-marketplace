//! Pernix engine: commands, event log, subscriptions, liveness.

// Graph edges fixed by design.md; used by later specs.
use pernix_model as _;
use pernix_orca as _;
use pernix_rules as _;
use pernix_store as _;

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-engine");
    }
}
