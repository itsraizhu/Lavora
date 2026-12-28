//! Shared foundational constants and small utilities used across Lavora crates.
//! Avoid turning this crate into an unstructured dumping ground.

pub const APP_NAME: &str = "Lavora";
pub const API_V1_BASE_PATH: &str = "/api/v1";

#[cfg(test)]
mod tests {
    use super::{API_V1_BASE_PATH, APP_NAME};

    #[test]
    fn exposes_expected_foundation_constants() {
        assert_eq!(APP_NAME, "Lavora");
        assert_eq!(API_V1_BASE_PATH, "/api/v1");
    }
}
