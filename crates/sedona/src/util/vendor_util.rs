//! Port of `sedona.util.VendorUtil`: utility functions for working with vendors.

use super::{Exception, Result};

/// Checks the given vendor name against the following rules.  If any of the rules are
/// broken, an Exception is returned.
///
/// * vendor name is alphanumeric
/// * 0 < vendor name length <= 32
pub fn check_vendor_name(vendor: &str) -> Result<()> {
    let len = super::java::string_length(vendor);
    if len == 0 {
        return Err(Exception::exception(format!("Invalid vendor name '{}' (size is zero)", vendor)));
    }
    if len > 32 {
        return Err(Exception::exception(format!("Invalid vendor name '{}' (size > 32 chars)", vendor)));
    }
    for c in vendor.chars() {
        if c.is_ascii_alphanumeric() {
            continue;
        }
        // (sic) the misspelling is the original's
        return Err(Exception::exception(format!("Invalid vendor name '{}' (must be allphanumeric)", vendor)));
    }
    Ok(())
}

/// Checks the given platformId to make sure that it is prefixed with
/// `vendor.toLowerCase() + "-"`.  If `platform_id` is `None` no checking is done.
pub fn check_platform_prefix(vendor: &str, platform_id: Option<&str>) -> Result<()> {
    let platform_id = match platform_id {
        Some(p) => p,
        None => return Ok(()),
    };
    let required_prefix = format!("{}-", crate::util::locale_case::to_lower_case_default(vendor));
    if !platform_id.starts_with(&required_prefix) {
        return Err(Exception::exception(format!(
            "Platform id must be prefixed with '{}' (case-sensitive)",
            required_prefix
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_name() {
        assert!(check_vendor_name("Tridium").is_ok());
        assert!(check_vendor_name("a1B2").is_ok());
        assert_eq!(check_vendor_name("").unwrap_err().message(), "Invalid vendor name '' (size is zero)");
        let long = "a".repeat(33);
        assert_eq!(
            check_vendor_name(&long).unwrap_err().message(),
            format!("Invalid vendor name '{}' (size > 32 chars)", long)
        );
        assert!(check_vendor_name(&"a".repeat(32)).is_ok());
        assert_eq!(
            check_vendor_name("a b").unwrap_err().message(),
            "Invalid vendor name 'a b' (must be allphanumeric)"
        );
    }

    #[test]
    fn platform_prefix() {
        assert!(check_platform_prefix("Tridium", None).is_ok());
        assert!(check_platform_prefix("Tridium", Some("tridium-generic-unix")).is_ok());
        assert_eq!(
            check_platform_prefix("Tridium", Some("Tridium-x")).unwrap_err().message(),
            "Platform id must be prefixed with 'tridium-' (case-sensitive)"
        );
    }
}
