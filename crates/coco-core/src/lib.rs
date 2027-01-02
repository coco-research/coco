//! Shared core primitives for Coco Rust tools (Wave R0a workspace stub).
#![forbid(unsafe_code)]

pub mod json;

/// Crate version exposed to sibling Coco workspace binaries.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Canonical crate identifier for workspace metadata checks.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_metadata_is_populated() {
        assert!(!VERSION.is_empty());
        assert_eq!(CRATE_NAME, "coco-core");
    }
}
