//! Port of `sedona.util.UserUtil`: utility functions for working with Sedona users and their
//! associated SHA-1 digests.

use super::sha1::sha1;
use crate::buf::Buf;

/// The SHA-1 digest of `user:pass` (UTF-8), which is what Sedona stores and exchanges as a
/// user's credentials.
pub fn credentials(user: &str, pass: &str) -> [u8; 20] {
    let text = format!("{}:{}", user, pass);
    sha1(text.as_bytes())
}

/// `UserUtil.main`: print the digest of the user/password given on the command line.
/// Returns the text the original prints to standard output.
pub fn main(args: &[String]) -> String {
    if args.len() < 2 {
        return "usage: UserUtil <user> <pass>\n".to_string();
    }
    let user = &args[0];
    let pass = &args[1];
    let buf = Buf::from_bytes(credentials(user, pass).to_vec());
    format!("User:   {}:{}\nDigest: {}\nBase64: {}\n", user, pass, buf, buf.encode_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest() {
        let d = credentials("admin", "");
        let hex: String = d.iter().map(|b| format!("{:02x}", b)).collect();
        // sha1("admin:")
        assert_eq!(hex, crate::util::array_util::to_hex(&crate::util::sha1::sha1(b"admin:"), 0, 20));
        assert_eq!(main(&[]), "usage: UserUtil <user> <pass>\n");
        let out = main(&["a".to_string(), "b".to_string()]);
        assert!(out.starts_with("User:   a:b\nDigest: 0x["));
        assert!(out.contains("\nBase64: "));
    }
}
