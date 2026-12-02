//! Port of `sedona.util.FileUtil`: handy utility methods for files.

use super::log::Log;
use super::{Exception, Result};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Get the base name without the extension for the specified file name.  The extension
/// appears after the last '.' in the file name.  Return file_name if no '.' appears in the
/// file name (or only as its first character).
pub fn get_base(file_name: &str) -> &str {
    match file_name.rfind('.') {
        Some(x) if x >= 1 => &file_name[..x],
        _ => file_name,
    }
}

/// Get the extension for the specified file name.  The extension appears after the last
/// '.' in the file name.  Return `None` if no '.' appears in the file name (or only as its
/// first character).
pub fn get_extension(file_name: &str) -> Option<&str> {
    match file_name.rfind('.') {
        Some(x) if x >= 1 => Some(&file_name[x + 1..]),
        _ => None,
    }
}

/// Read the specified number of bytes from the input stream into a byte array.
pub fn read(mut input: impl Read, size: i64) -> Result<Vec<u8>> {
    if size < 0 || size > i32::MAX as i64 {
        return Err(Exception::io(format!("Invalid size {}", size)));
    }
    let sz = size as usize;
    let mut buf = vec![0u8; sz];
    let mut count = 0;
    while count < sz {
        let n = read_retry(&mut input, &mut buf[count..])?;
        if n == 0 {
            return Err(Exception::io("Unexpected EOF"));
        }
        count += n;
    }
    Ok(buf)
}

/// Read the specified number of bytes off the given input stream to the specified output
/// stream.
pub fn pipe_n(mut input: impl Read, mut size: i64, mut out: impl Write) -> Result<()> {
    let mut buf = [0u8; 4096];
    while size > 0 {
        let want = size.min(buf.len() as i64) as usize;
        let n = read_retry(&mut input, &mut buf[..want])?;
        if n == 0 {
            return Err(Exception::io("Unexpected EOF"));
        }
        out.write_all(&buf[..n])?;
        size -= n as i64;
    }
    Ok(())
}

/// Copy the input stream to the output stream until the input stream reaches its end.
pub fn pipe(mut input: impl Read, mut out: impl Write) -> Result<()> {
    let mut buf = [0u8; 4096];
    loop {
        let n = read_retry(&mut input, &mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
    }
    Ok(())
}

fn read_retry(input: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    loop {
        match input.read(buf) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            other => return other,
        }
    }
}

/// Read a UTF-8 file into an array of lines.
pub fn read_lines(f: &Path) -> Result<Vec<String>> {
    read_lines_from(fs::File::open(f)?)
}

/// Read a UTF-8 stream into an array of lines.  Lines end at `\n`, `\r` or `\r\n` (as
/// `BufferedReader.readLine` splits them); malformed UTF-8 is replaced.
pub fn read_lines_from(mut input: impl Read) -> Result<Vec<String>> {
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut pending = false; // chars seen since the last terminator
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => {
                lines.push(std::mem::take(&mut cur));
                pending = false;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                lines.push(std::mem::take(&mut cur));
                pending = false;
            }
            _ => {
                cur.push(c);
                pending = true;
            }
        }
    }
    if pending {
        lines.push(cur);
    }
    Ok(lines)
}

/// `java.io.UnixFileSystem.normalize`, as applied by every `java.io.File` constructor:
/// repeated separators collapse to one and a trailing separator is dropped (except for
/// the root "/").  Non-UTF-8 paths are returned unchanged.
pub fn normalize(path: &Path) -> PathBuf {
    match path.to_str() {
        Some(s) => PathBuf::from(normalize_str(s)),
        None => path.to_path_buf(),
    }
}

/// String form of [`normalize`].
pub fn normalize_str(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut prev_slash = false;
    for c in path.chars() {
        if c == '/' {
            if prev_slash {
                continue;
            }
            prev_slash = true;
        } else {
            prev_slash = false;
        }
        out.push(c);
    }
    if out.len() > 1 && out.ends_with('/') {
        out.pop();
    }
    out
}

/// `new File(parent, child)`: the child is always appended to the parent, even when it
/// starts with a separator (`Path::join` would replace the parent with an absolute child).
/// An empty child names the parent itself.  Both parts are normalized the way
/// `java.io.File` does (`UnixFileSystem.normalize` + `resolve`).
pub fn child(parent: &Path, child: &str) -> PathBuf {
    let (Some(p), c) = (parent.to_str(), normalize_str(child)) else {
        let rel = child.trim_start_matches('/');
        return if rel.is_empty() { parent.to_path_buf() } else { parent.join(rel) };
    };
    let p = normalize_str(p);
    if c.is_empty() {
        return PathBuf::from(p);
    }
    let s = if c.starts_with('/') {
        if p == "/" { c } else { p + &c }
    } else if p == "/" {
        p + &c
    } else {
        p + "/" + &c
    };
    PathBuf::from(s)
}

/// Make a directory (and its parents).
pub fn mkdir(dir: &Path, log: Option<&Log>) -> Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    if let Some(log) = log {
        log.debug(&format!("    MakeDir [{}]", dir.display()));
    }
    if fs::create_dir_all(dir).is_err() {
        return Err(Exception::io(format!("Cannot make directory: {}", dir.display())));
    }
    Ok(())
}

/// Copy a directory or a data file by routing to copy_dir() or copy_file().
pub fn copy(old_file: &Path, new_file: &Path, log: Option<&Log>) -> Result<()> {
    if let Some(log) = log {
        log.debug(&format!("    Copy [{} -> {}]", old_file.display(), new_file.display()));
    }
    if new_file.exists() {
        return Err(Exception::io(format!("Cannot copy to existing file: {}", new_file.display())));
    }
    if old_file.is_dir() {
        copy_dir(old_file, new_file, log)
    } else {
        copy_file(old_file, new_file)
    }
}

/// Copy directory recursively.
pub fn copy_dir(old_file: &Path, new_file: &Path, log: Option<&Log>) -> Result<()> {
    if !new_file.exists() && fs::create_dir_all(new_file).is_err() {
        return Err(Exception::io(format!("Cannot make dir: {}", new_file.display())));
    }
    for entry in fs::read_dir(old_file)? {
        let entry = entry?;
        copy(&entry.path(), &new_file.join(entry.file_name()), log)?;
    }
    Ok(())
}

/// Copy file contents: as many bytes as `old_file`'s length when the copy starts (whole
/// 4 KiB reads, so up to the end of the read that reaches that length), failing with
/// `EOFException: Early EOF in input file` if the file is shorter by then.
pub fn copy_file(old_file: &Path, new_file: &Path) -> Result<()> {
    let mut out = super::create_output(new_file)?;
    let mut input = super::open_input(old_file)?;
    // File.length(): 0 when it cannot be determined
    let size = fs::metadata(old_file).map(|m| m.len()).unwrap_or(0);
    let mut buf = [0u8; 4096];
    let mut copied: u64 = 0;
    while copied < size {
        let n = loop {
            match input.read(&mut buf) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                other => break other?,
            }
        };
        if n == 0 {
            return Err(Exception::new("java.io.EOFException", "Early EOF in input file"));
        }
        out.write_all(&buf[..n])?;
        copied += n as u64;
    }
    out.flush()?;
    Ok(())
}

/// Recursively delete a file or directory.
pub fn delete(file: &Path, log: Option<&Log>) -> Result<()> {
    // `if (!file.exists()) return;`: exists() follows links, so a dangling symlink is left
    // in place (and deleting its directory then fails with `Cannot delete: <dir>`).
    if !file.exists() {
        return Ok(());
    }
    if let Some(log) = log {
        log.debug(&format!("    Delete [{}]", file.display()));
    }
    let is_real_dir = fs::symlink_metadata(file).map(|m| m.is_dir()).unwrap_or(false);
    if is_real_dir {
        for entry in fs::read_dir(file)? {
            delete(&entry?.path(), log)?;
        }
    }
    let removed = if is_real_dir { fs::remove_dir(file) } else { fs::remove_file(file) };
    if removed.is_err() {
        return Err(Exception::io(format!("Cannot delete: {}", file.display())));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_is_always_appended() {
        let p = Path::new("/base");
        assert_eq!(child(p, "a/b"), Path::new("/base/a/b"));
        assert_eq!(child(p, "/etc"), Path::new("/base/etc"));
        assert_eq!(child(p, "//etc/x.xml"), Path::new("/base/etc/x.xml"));
        assert_eq!(child(p, ""), Path::new("/base"));
        assert_eq!(child(p, "/"), Path::new("/base"));
        assert_eq!(child(p, "/src//native/vm/").to_str(), Some("/base/src/native/vm"));
        assert_eq!(child(Path::new("/base//x/"), "nope/").to_str(), Some("/base/x/nope"));
        assert_eq!(child(Path::new("/"), "a").to_str(), Some("/a"));
    }

    #[test]
    fn normalize_like_java_file() {
        assert_eq!(normalize_str("/tmp//rv-1/"), "/tmp/rv-1");
        assert_eq!(normalize_str("o/"), "o");
        assert_eq!(normalize_str("/"), "/");
        assert_eq!(normalize_str("//"), "/");
        assert_eq!(normalize_str(""), "");
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sedona-file-util-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn names() {
        assert_eq!(get_base("foo.txt"), "foo");
        assert_eq!(get_base("foo.tar.gz"), "foo.tar");
        assert_eq!(get_base("foo"), "foo");
        assert_eq!(get_base(".hidden"), ".hidden");
        assert_eq!(get_extension("foo.txt"), Some("txt"));
        assert_eq!(get_extension("foo."), Some(""));
        assert_eq!(get_extension("foo"), None);
        assert_eq!(get_extension(".hidden"), None);
    }

    #[test]
    fn streams() {
        assert_eq!(read(&b"hello"[..], 3).unwrap(), b"hel");
        assert_eq!(read(&b"hello"[..], 9).unwrap_err().to_java_string(), "java.io.IOException: Unexpected EOF");
        assert_eq!(read(&b"hello"[..], -1).unwrap_err().message(), "Invalid size -1");
        let mut out = Vec::new();
        pipe_n(&b"hello world"[..], 5, &mut out).unwrap();
        assert_eq!(out, b"hello");
        assert_eq!(pipe_n(&b"abc"[..], 5, &mut out).unwrap_err().message(), "Unexpected EOF");
        let big = vec![7u8; 10_000];
        let mut out = Vec::new();
        pipe(&big[..], &mut out).unwrap();
        assert_eq!(out, big);
        assert_eq!(read_lines_from(&b"a\nb\r\nc\rd"[..]).unwrap(), vec!["a", "b", "c", "d"]);
        assert_eq!(read_lines_from(&b"a\n\nb\n"[..]).unwrap(), vec!["a", "", "b"]);
        assert_eq!(read_lines_from(&b""[..]).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn files() {
        let dir = temp_dir("files");
        let a = dir.join("a");
        mkdir(&a.join("b/c"), None).unwrap();
        mkdir(&a.join("b/c"), None).unwrap();
        fs::write(a.join("b/c/x.txt"), b"line1\nline2\n").unwrap();
        fs::write(a.join("top.bin"), [0u8, 1, 2]).unwrap();
        assert_eq!(read_lines(&a.join("b/c/x.txt")).unwrap(), vec!["line1", "line2"]);

        let copy_to = dir.join("copy");
        copy(&a, &copy_to, None).unwrap();
        assert_eq!(fs::read(copy_to.join("b/c/x.txt")).unwrap(), b"line1\nline2\n");
        assert_eq!(fs::read(copy_to.join("top.bin")).unwrap(), [0u8, 1, 2]);
        let e = copy(&a, &copy_to, None).unwrap_err();
        assert_eq!(e.message(), format!("Cannot copy to existing file: {}", copy_to.display()));

        delete(&copy_to, None).unwrap();
        assert!(!copy_to.exists());
        delete(&copy_to, None).unwrap(); // deleting nothing is fine
        delete(&dir, None).unwrap();
        assert!(!dir.exists());
    }

    #[cfg(unix)]
    #[test]
    fn delete_skips_dangling_symlink() {
        let dir = temp_dir("dangling");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let link = dir.join("x");
        std::os::unix::fs::symlink("/nonexistent-sedona-target", &link).unwrap();
        // the link itself is skipped, as File.exists() is false for it
        delete(&link, None).unwrap();
        assert!(fs::symlink_metadata(&link).is_ok());
        // so the directory holding it cannot be deleted
        let e = delete(&dir, None).unwrap_err();
        assert_eq!(e.to_java_string(), format!("java.io.IOException: Cannot delete: {}", dir.display()));
        fs::remove_file(&link).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
}
