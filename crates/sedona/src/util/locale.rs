//! The subset of `java.util.Locale` the port needs: the JDK's default *format* locale
//! (`Locale.getDefault(Locale.Category.FORMAT)`, what `new SimpleDateFormat(pattern)` uses),
//! which selects the zone names `Abstime.toString()` prints (see [`super::time_zone`]).
//!
//! The JDK derives the locale natively at startup (`java_props_md.c`,
//! `java_props_macosx.c`); this module follows that code:
//!
//! * macOS: the first of the user's preferred languages (`CFLocaleCopyPreferredLanguages`:
//!   `en-CA`, `zh-Hans-CN`); when it carries no region, the region of the current
//!   `CFLocale` (`CFLocaleCopyCurrent`: `en_CA`) is appended.  As in the JDK the
//!   preferences come through CoreFoundation (and so `cfprefsd`), which reads the real
//!   user's preferences whatever `HOME` says.  The tag becomes `lang_CC@Script`, and
//!   `ParseLocale` keeps the script only if it is one of the scripts it knows.  Without a
//!   preferred language the POSIX locale is used: `setlocale(LC_CTYPE, NULL)` after
//!   `setlocale(LC_ALL, "")`, and `LANG` where that is `C` (`getPosixLocale`).
//! * other Unix systems: the `LC_CTYPE` locale of the environment (`LC_ALL`, else `LC_CTYPE`,
//!   else `LANG`), `C` / `POSIX` / unset being `en_US`, parsed as
//!   `language_COUNTRY.encoding@variant`.

//! Differences from the JDK, documented rather than reproduced: on Linux the JDK only takes a
//! locale that `setlocale` accepts (i.e. one that is installed, else `en_US`) and maps a few
//! bare language names to a default country (`locale_aliases`); this port takes the
//! environment as it is.  `-Duser.language` and friends have no counterpart (there is no
//! command line of a JVM).

use std::sync::OnceLock;

/// A locale: language, script, country and variant, normalized as `java.util.Locale` does.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Locale {
    pub language: String,
    pub script: String,
    pub country: String,
    pub variant: String,
}

impl Locale {
    /// `new Locale(language, country, variant)` plus a script: the language is lower case
    /// (with the JDK's old-code mapping `iw` -> `he`, `in` -> `id`, `ji` -> `yi`), the script
    /// title case, the country upper case.
    pub fn new(language: &str, script: &str, country: &str, variant: &str) -> Locale {
        let language = match language.to_ascii_lowercase().as_str() {
            "iw" => "he".to_string(),
            "in" => "id".to_string(),
            "ji" => "yi".to_string(),
            l => l.to_string(),
        };
        let mut s = script.to_ascii_lowercase();
        if let Some(c) = s.get_mut(0..1) {
            c.make_ascii_uppercase();
        }
        Locale { language, script: s, country: country.to_ascii_uppercase(), variant: variant.to_string() }
    }

    /// `Locale.US`
    pub fn us() -> Locale {
        Locale::new("en", "", "US", "")
    }

    /// Parse a BCP 47 style tag as macOS writes them (`en-CA`, `zh-Hans-CN`, `es-419`), or a
    /// POSIX style one with underscores (`en_CA`).  Unknown trailing parts become the
    /// variant.
    pub fn from_tag(tag: &str) -> Locale {
        let mut parts = tag.split(['-', '_']).filter(|p| !p.is_empty());
        let language = parts.next().unwrap_or("");
        let mut script = "";
        let mut country = "";
        let mut variant = Vec::new();
        for p in parts {
            if script.is_empty() && country.is_empty() && variant.is_empty() && p.len() == 4 && p.bytes().all(|b| b.is_ascii_alphabetic()) {
                script = p;
            } else if country.is_empty()
                && variant.is_empty()
                && ((p.len() == 2 && p.bytes().all(|b| b.is_ascii_alphabetic())) || (p.len() == 3 && p.bytes().all(|b| b.is_ascii_digit())))
            {
                country = p;
            } else {
                variant.push(p);
            }
        }
        Locale::new(language, script, country, &variant.join("_"))
    }

    /// The key of the zone name tables: `language-script-country-variant`.
    pub fn key(&self) -> String {
        format!("{}-{}-{}-{}", self.language, self.script, self.country, self.variant)
    }

    /// `Locale.getDefault(Locale.Category.FORMAT)`, determined once per process.
    pub fn default_format() -> &'static Locale {
        static DEFAULT: OnceLock<Locale> = OnceLock::new();
        DEFAULT.get_or_init(|| detect("LC_CTYPE"))
    }

    /// `Locale.getDefault()`, what `String.toLowerCase()` uses, determined once per process.
    /// The JDK sets `user.language` and friends from the *display* locale, which
    /// `ParseLocale(LC_MESSAGES)` derives: on macOS the same preferred language as the
    /// format locale (with `getPosixLocale(LC_MESSAGES)` as the fallback), elsewhere the
    /// `LC_MESSAGES` locale of the environment (`LC_ALL`, else `LC_MESSAGES`, else `LANG`).
    pub fn get_default() -> &'static Locale {
        static DEFAULT: OnceLock<Locale> = OnceLock::new();
        DEFAULT.get_or_init(|| detect("LC_MESSAGES"))
    }
}

/// The locale of the C library category `category` (`LC_CTYPE` or `LC_MESSAGES`), as the
/// JDK's `ParseLocale(category)` determines it.
fn detect(category: &str) -> Locale {
    #[cfg(target_os = "macos")]
    {
        if let Some(lang) = cf::preferred_language() {
            return macos_locale(&lang, cf::current_locale_identifier().as_deref());
        }
        let env = |name: &str| std::env::var(name).ok();
        posix_locale(|name| if name == "LC_ALL" { Some(macos_setlocale(category, env, installed_locale)) } else { None })
    }
    #[cfg(not(target_os = "macos"))]
    posix_locale(|name| std::env::var(if name == "LC_CTYPE" { category } else { name }).ok())
}

/// The script modifiers (`@latin`, `@Latn`) the JDK's `ParseLocale` maps to a script
/// (`script_names` of `locale_str.h`; the spelled-out ones are Linux only).
fn script_of_modifier(modifier: &str) -> Option<&'static str> {
    const SCRIPTS: [&str; 10] = ["Arab", "Cyrl", "Deva", "Ethi", "Hans", "Hant", "Latn", "Sund", "Syrc", "Tfng"];
    if let Some(s) = SCRIPTS.iter().find(|s| **s == modifier) {
        return Some(s);
    }
    if cfg!(target_os = "macos") {
        return None;
    }
    match modifier {
        "latin" | "iqtelif" => Some("Latn"),
        "cyrillic" => Some("Cyrl"),
        "devanagari" => Some("Deva"),
        _ => None,
    }
}

/// The locale of the POSIX environment, read through `env`: what `setlocale(LC_ALL, "")`
/// then `setlocale(LC_CTYPE, NULL)` return, parsed like the JDK's `ParseLocale`.
pub fn posix_locale(env: impl Fn(&str) -> Option<String>) -> Locale {
    let lc = ["LC_ALL", "LC_CTYPE", "LANG"].iter().filter_map(|n| env(n)).find(|v| !v.is_empty());
    let lc = match lc.as_deref() {
        None | Some("C") | Some("POSIX") => "en_US".to_string(),
        Some(v) => v.to_string(),
    };
    // language_country.encoding@variant
    let (base, rest) = match lc.find(['.', '@']) {
        Some(i) => (&lc[..i], &lc[i..]),
        None => (lc.as_str(), ""),
    };
    let modifier = rest.find('@').map(|i| &rest[i + 1..]).unwrap_or("");
    let (language, country) = match base.find('_') {
        Some(i) => (&base[..i], &base[i + 1..]),
        None => (base, ""),
    };
    // only the modifiers the JDK knows map to a script or variant
    let (script, variant) = match (script_of_modifier(modifier), modifier) {
        (Some(s), _) => (s, ""),
        (None, "nynorsk") => ("", "NY"),
        _ => ("", ""),
    };
    let language = if language.is_empty() { "en" } else { language };
    Locale::new(language, script, country, variant)
}

/// macOS `getPosixLocale(LC_CTYPE)`: `setlocale(LC_CTYPE, NULL)` after the JDK's
/// `setlocale(LC_ALL, "")`, which fails (leaving `C`) unless every category's locale is
/// `C`, `POSIX` or installed; `LANG` instead of `C`.  `installed` tells whether a locale
/// name exists (`/usr/share/locale/<name>`).
pub fn macos_setlocale_ctype(env: impl Fn(&str) -> Option<String>, installed: impl Fn(&str) -> bool) -> String {
    macos_setlocale("LC_CTYPE", env, installed)
}

/// [`macos_setlocale_ctype`] for any category: `getPosixLocale(category)`.
pub fn macos_setlocale(category: &str, env: impl Fn(&str) -> Option<String>, installed: impl Fn(&str) -> bool) -> String {
    let var = |name: &str| env(name).filter(|v| !v.is_empty());
    let effective = |category: &str| var("LC_ALL").or_else(|| var(category)).or_else(|| var("LANG")).unwrap_or_else(|| "C".to_string());
    let categories = ["LC_COLLATE", "LC_CTYPE", "LC_MONETARY", "LC_NUMERIC", "LC_TIME", "LC_MESSAGES"];
    let ok = categories.iter().all(|c| {
        let name = effective(c);
        name == "C" || name == "POSIX" || installed(&name)
    });
    let ctype = if ok { effective(category) } else { "C".to_string() };
    if ctype == "C" {
        // getenv("LANG"); unset: ParseLocale's en_US
        return env("LANG").unwrap_or_else(|| "C".to_string());
    }
    ctype
}

#[cfg(target_os = "macos")]
fn installed_locale(name: &str) -> bool {
    !name.contains('/') && name != "." && name != ".." && std::path::Path::new("/usr/share/locale").join(name).is_dir()
}

/// macOS: the JDK's `getMacOSXLocale(LC_CTYPE)` from the first preferred language and the
/// current `CFLocale`'s identifier, then `convertToPOSIXLocale` and `ParseLocale`.
pub fn macos_locale(language: &str, current: Option<&str>) -> Locale {
    let mut lang = language.to_string();
    // "en" or "en-Latn": no region, take the one of the current CFLocale (everything after
    // its last '_', a modifier such as "@rg=..." included, which ParseLocale then drops)
    let needs_region = match lang.find('-') {
        None => true,
        Some(i) => lang.len() - i == 5,
    };
    if needs_region {
        if let Some(i) = current.and_then(|c| c.rfind('_')) {
            lang.push('-');
            lang.push_str(&current.unwrap_or("")[i + 1..]);
        }
    }
    let lang = lang.split('@').next().unwrap_or("");
    let mut l = Locale::from_tag(lang);
    // ParseLocale keeps only the scripts of its table
    if script_of_modifier(&l.script).is_none() {
        l.script.clear();
    }
    l
}

/// The calls of the JDK's `getMacOSXLocale` into CoreFoundation.
#[cfg(target_os = "macos")]
mod cf {
    use std::ffi::{c_char, c_void, CStr};

    type CFTypeRef = *const c_void;
    type CFIndex = isize;
    type CFStringEncoding = u32;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> CFTypeRef;
        fn CFArrayGetCount(array: CFTypeRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(array: CFTypeRef, index: CFIndex) -> CFTypeRef;
        fn CFStringGetCString(string: CFTypeRef, buffer: *mut c_char, size: CFIndex, encoding: CFStringEncoding) -> u8;
        fn CFStringGetSystemEncoding() -> CFStringEncoding;
        fn CFLocaleCopyCurrent() -> CFTypeRef;
        fn CFLocaleGetIdentifier(locale: CFTypeRef) -> CFTypeRef;
        fn CFRelease(cf: CFTypeRef);
    }

    /// `LOCALEIDLENGTH` of the JDK: longer strings do not convert.
    const LOCALE_ID_LENGTH: usize = 128;

    // SAFETY (all `unsafe` below): the JDK reads these preferences through CoreFoundation,
    // which merges the user's preference domains through cfprefsd; there is no safe API or
    // file that gives the same answer (the preference files ignore `HOME` overrides only
    // through cfprefsd).  Each call follows CoreFoundation's ownership rules: the "Copy"
    // results are released once, the "Get" results are borrowed from a live owner, null
    // results are checked, and CFStringGetCString writes at most `size` bytes, NUL
    // terminated, into a buffer of that size.

    /// `CFStringGetCString(s, buf, LOCALEIDLENGTH, CFStringGetSystemEncoding())`
    fn string(s: CFTypeRef) -> Option<String> {
        if s.is_null() {
            return None;
        }
        let mut buf = [0u8; LOCALE_ID_LENGTH];
        // SAFETY: see above; `s` is a live CFString, `buf` holds LOCALE_ID_LENGTH bytes
        let ok = unsafe {
            CFStringGetCString(s, buf.as_mut_ptr().cast::<c_char>(), LOCALE_ID_LENGTH as CFIndex, CFStringGetSystemEncoding())
        };
        if ok == 0 {
            return None;
        }
        Some(CStr::from_bytes_until_nul(&buf).ok()?.to_string_lossy().into_owned())
    }

    /// The first of `CFLocaleCopyPreferredLanguages()`, if any.
    pub fn preferred_language() -> Option<String> {
        // SAFETY: see above; the array is released after its first element is copied out
        unsafe {
            let languages = CFLocaleCopyPreferredLanguages();
            if languages.is_null() {
                return None;
            }
            let first = if CFArrayGetCount(languages) > 0 { string(CFArrayGetValueAtIndex(languages, 0)) } else { None };
            CFRelease(languages);
            first
        }
    }

    /// `CFLocaleGetIdentifier(CFLocaleCopyCurrent())`
    pub fn current_locale_identifier() -> Option<String> {
        // SAFETY: see above; the identifier is copied out before the locale is released
        unsafe {
            let locale = CFLocaleCopyCurrent();
            if locale.is_null() {
                return None;
            }
            let id = string(CFLocaleGetIdentifier(locale));
            CFRelease(locale);
            id
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags() {
        assert_eq!(Locale::from_tag("en-CA").key(), "en--CA-");
        assert_eq!(Locale::from_tag("zh-Hans-CN").key(), "zh-Hans-CN-");
        assert_eq!(Locale::from_tag("es-419").key(), "es--419-");
        assert_eq!(Locale::from_tag("en").key(), "en---");
        assert_eq!(Locale::from_tag("iw_IL").key(), "he--IL-");
        assert_eq!(Locale::us().key(), "en--US-");
    }

    #[test]
    fn posix() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |n: &str| pairs.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string());
        assert_eq!(posix_locale(env(&[])).key(), "en--US-");
        assert_eq!(posix_locale(env(&[("LANG", "C")])).key(), "en--US-");
        assert_eq!(posix_locale(env(&[("LANG", "de_DE.UTF-8")])).key(), "de--DE-");
        assert_eq!(posix_locale(env(&[("LANG", "de_DE.UTF-8"), ("LC_CTYPE", "fr_CA")])).key(), "fr--CA-");
        assert_eq!(posix_locale(env(&[("LC_ALL", "ja_JP"), ("LC_CTYPE", "fr_CA")])).key(), "ja--JP-");
        // the spelled-out script modifiers are Linux only in ParseLocale's table
        let latin = if cfg!(target_os = "macos") { "sr--RS-" } else { "sr-Latn-RS-" };
        assert_eq!(posix_locale(env(&[("LANG", "sr_RS.UTF-8@latin")])).key(), latin);
        assert_eq!(posix_locale(env(&[("LANG", "sr_RS.UTF-8@Latn")])).key(), "sr-Latn-RS-");
        assert_eq!(posix_locale(env(&[("LANG", "en_GB@euro")])).key(), "en--GB-");
    }

    /// `getPosixLocale`: `LANG` where the C library's `LC_CTYPE` is `C` (macOS fallback).
    #[test]
    fn macos_posix_fallback() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |n: &str| pairs.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string());
        let installed = |n: &str| ["fr_FR.UTF-8", "de_DE.UTF-8"].contains(&n);
        let ctype = |pairs| macos_setlocale_ctype(env(pairs), installed);
        assert_eq!(ctype(&[("LC_ALL", "C"), ("LANG", "fr_FR.UTF-8")]), "fr_FR.UTF-8");
        assert_eq!(ctype(&[("LC_CTYPE", "C"), ("LANG", "fr_FR.UTF-8")]), "fr_FR.UTF-8");
        assert_eq!(ctype(&[("LC_CTYPE", "de_DE.UTF-8"), ("LANG", "fr_FR.UTF-8")]), "de_DE.UTF-8");
        // an unknown locale makes setlocale(LC_ALL, "") fail: C, so LANG
        assert_eq!(ctype(&[("LC_TIME", "xx_YY"), ("LC_CTYPE", "de_DE.UTF-8"), ("LANG", "fr_FR.UTF-8")]), "fr_FR.UTF-8");
        assert_eq!(ctype(&[("LC_ALL", "POSIX"), ("LANG", "fr_FR.UTF-8")]), "POSIX");
        assert_eq!(ctype(&[("LC_ALL", "C")]), "C");
        let parsed = |pairs| posix_locale(|n: &str| if n == "LC_ALL" { Some(ctype(pairs)) } else { None }).key();
        assert_eq!(parsed(&[("LC_ALL", "C"), ("LANG", "fr_FR.UTF-8")]), "fr--FR-");
        assert_eq!(parsed(&[("LC_ALL", "POSIX"), ("LANG", "fr_FR.UTF-8")]), "en--US-");
        assert_eq!(parsed(&[]), "en--US-");
    }

    /// `getMacOSXLocale` + `convertToPOSIXLocale` + `ParseLocale`
    #[test]
    fn macos_preferences() {
        assert_eq!(macos_locale("en-CA", Some("en_CA")).key(), "en--CA-");
        assert_eq!(macos_locale("fr", Some("de_DE")).key(), "fr--DE-");
        assert_eq!(macos_locale("en", Some("en_US@rg=gbzzzz")).key(), "en--US-");
        assert_eq!(macos_locale("zh-Hans", Some("zh_CN")).key(), "zh-Hans-CN-");
        assert_eq!(macos_locale("zh-Hant-TW", None).key(), "zh-Hant-TW-");
        assert_eq!(macos_locale("es-419", Some("es_ES")).key(), "es--419-");
        assert_eq!(macos_locale("en", None).key(), "en---");
        // scripts ParseLocale does not know are dropped
        assert_eq!(macos_locale("ff-Adlm-GN", Some("en_US")).key(), "ff--GN-");
        assert_eq!(macos_locale("sr-Latn-RS", None).key(), "sr-Latn-RS-");
    }
}
