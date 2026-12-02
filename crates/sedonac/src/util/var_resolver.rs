//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   15 June 09  Matthew Giannini  Creation
//

//! Port of `sedonac.util.VarResolver`: resolves `${var}` references in strings (kit
//! versions, platform ids) against environment variables, `sedona.properties` and
//! overrides.

use sedona::util::properties::Properties;
use sedona::util::Exception;

/// `sedonac.util.VarResolver`
#[derive(Debug, Clone, Default)]
pub struct VarResolver {
    pub vars: Option<Properties>,
}

impl VarResolver {
    /// `new VarResolver()`
    pub fn new() -> VarResolver {
        VarResolver { vars: None }
    }

    /// `new VarResolver(vars)`
    pub fn with_vars(vars: Properties) -> VarResolver {
        VarResolver { vars: Some(vars) }
    }

    /// `resolve(pattern)`
    pub fn resolve(&self, pattern: &str) -> Result<String, Exception> {
        self.resolve_with(pattern, Some(&Properties::new()))
    }

    /// `resolve(pattern, overrides)`
    ///
    /// `$$` is an escaped `$`; `${name}` is replaced by the value of the variable.  Every
    /// problem is a plain `java.lang.Exception`.
    pub fn resolve_with(&self, pattern: &str, overrides: Option<&Properties>) -> Result<String, Exception> {
        let chars: Vec<u16> = pattern.encode_utf16().collect();
        let len = chars.len();
        let sub = |end: usize| String::from_utf16_lossy(&chars[..end.min(len)]);
        // pattern.charAt(i), throwing IndexOutOfBoundsException past the end
        let end_of_pattern = || Exception::exception(format!("Unexpected end of pattern: '{}'", pattern));
        let char_at = |i: usize| -> Result<u16, Exception> { chars.get(i).copied().ok_or_else(end_of_pattern) };

        let mut resolved: Vec<u16> = Vec::with_capacity(len);
        let mut i = 0usize;
        while i < len {
            let mut c = chars[i];

            if c != u16::from(b'$') {
                resolved.push(c);
                i += 1;
                continue;
            }

            i += 1;
            c = char_at(i)?;
            // handle $$ escape sequence
            if c == u16::from(b'$') {
                resolved.push(c);
                i += 1;
                continue;
            } else if c != u16::from(b'{') {
                return Err(Exception::exception(format!("Expected '{{' after '{}'", sub(i))));
            }

            // parse variable name
            let mut variable: Vec<u16> = Vec::new();
            i += 1;
            c = char_at(i)?;
            if c == u16::from(b'}') {
                return Err(Exception::exception(format!("Empty patterns not allowed '{}'", sub(i + 1))));
            }
            while c != u16::from(b'}') {
                variable.push(c);
                i += 1;
                c = char_at(i)?;
            }

            let variable = String::from_utf16_lossy(&variable);
            let value = match self.get_value(&variable, overrides) {
                Some(v) => v,
                None => return Err(Exception::exception(format!("Could not resolve variable: ${{{}}}", variable))),
            };
            resolved.extend(value.encode_utf16());
            i += 1;
        }

        Ok(String::from_utf16_lossy(&resolved))
    }

    /// `getValue(variable, overrides)`.  A null `overrides` is the original's
    /// `NullPointerException`.
    fn get_value(&self, variable: &str, overrides: Option<&Properties>) -> Option<String> {
        if let Some(name) = variable.strip_prefix(OS) {
            std::env::var(name).ok()
        } else if let Some(name) = variable.strip_prefix(SEDONA) {
            // Special case to get version since it is not in Env properties
            if variable == format!("{}version", SEDONA) {
                return Some(sedona::env::version().to_string());
            }
            sedona::env::get_property(name).map(|s| s.to_string())
        } else {
            let overrides = overrides.unwrap_or_else(|| crate::namespace::throw("java.lang.NullPointerException", "overrides"));
            if let Some(v) = overrides.get_property(variable) {
                Some(v.to_string())
            } else {
                // `vars` is never null in the original (the no-arg constructor makes an
                // empty Properties)
                self.vars.as_ref().and_then(|v| v.get_property(variable)).map(|s| s.to_string())
            }
        }
    }
}

const OS: &str = "os.env.";
const SEDONA: &str = "sedona.env.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve() {
        let mut vars = Properties::new();
        vars.set_property("a", "1.2");
        let r = VarResolver::with_vars(vars);
        assert_eq!(r.resolve("x${a}y$$").unwrap(), "x1.2y$");
        assert_eq!(r.resolve("$x").unwrap_err().to_java_string(), "java.lang.Exception: Expected '{' after '$'");
        assert_eq!(r.resolve("${}").unwrap_err().message(), "Empty patterns not allowed '${}'");
        assert_eq!(r.resolve("${a").unwrap_err().message(), "Unexpected end of pattern: '${a'");
        assert_eq!(r.resolve("$").unwrap_err().message(), "Unexpected end of pattern: '$'");
        assert_eq!(r.resolve("${b}").unwrap_err().message(), "Could not resolve variable: ${b}");
        let mut o = Properties::new();
        o.set_property("a", "9");
        assert_eq!(r.resolve_with("${a}", Some(&o)).unwrap(), "9");
    }
}
