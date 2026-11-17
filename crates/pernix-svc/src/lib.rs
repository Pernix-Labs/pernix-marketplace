//! Pernix OS service integration: paths, service managers, single instance.

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(env!("CARGO_PKG_NAME"), "pernix-svc");
    }
}
