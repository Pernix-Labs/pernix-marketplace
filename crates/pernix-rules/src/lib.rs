//! Pernix workflow rules: transitions, gates, immutability.

// Graph edges fixed by design.md; used by later specs.
use pernix_model as _;

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-rules");
    }
}
