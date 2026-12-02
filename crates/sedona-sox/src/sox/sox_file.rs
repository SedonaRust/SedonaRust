//! Port of `sedona.sox.SoxFile` and its two implementations.  Owner: track (c).
//!
//! The file is handed to the transfer by value (`Box<dyn SoxFile>`): during a get the
//! `SoxReceiver` thread writes the chunks into it.  A [`MemoryFile`] shares its buffer
//! ([`SharedBuf`]) with the caller, who reads the result after the transfer (the Java
//! caller keeps its own reference to the `Buf`).

use super::msg::rd;
use crate::error::{Error, Result};
use sedona::util::{file_not_found, Exception};
use sedona::Buf;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// A `Buf` shared between a [`MemoryFile`] and the code that made it.
pub type SharedBuf = Arc<Mutex<Buf>>;

/// SoxFile is used to represent the local side of a file being read/written using
/// SoxClient.  There are two ready to use implementations - one for a file and another for
/// a `Buf`.
pub trait SoxFile: Send {
    /// Get the size of the file in bytes.
    fn size(&self) -> i32;

    /// Open this file for I/O.  Mode is "r" for reading and "w" for writing.
    fn open(&mut self, mode: &str) -> Result<()>;

    /// Read n bytes from the file's pos into the buffer.
    fn read(&mut self, pos: i32, buf: &mut Buf, n: i32) -> Result<()>;

    /// Write n bytes from the buffer to the file's pos.
    fn write(&mut self, pos: i32, buf: &mut Buf, n: i32) -> Result<()>;

    /// Close this file (errors are printed, not returned).
    fn close(&mut self);
}

/// `SoxFile.make(File)`: read/write to a file on the local file system.
pub fn make(f: &Path) -> Box<dyn SoxFile> {
    Box::new(LocalFile { file: f.to_path_buf(), fp: None })
}

/// `SoxFile.make(Buf)`: read/write to the given Buf, which remains in memory at all times.
pub fn make_buf(b: SharedBuf) -> Box<dyn SoxFile> {
    Box::new(MemoryFile { b })
}

fn lock(b: &SharedBuf) -> MutexGuard<'_, Buf> {
    b.lock().unwrap_or_else(|e| e.into_inner())
}

/// `RandomAccessFile` opened with `fp == null` (after `close`, or never opened).
fn no_fp() -> Error {
    Error::null_pointer("Cannot invoke \"java.io.RandomAccessFile.seek(long)\" because \"this.fp\" is null")
}

/// `SoxFile.LocalFile`: a `RandomAccessFile` (`"w"` opens `"rw"` and truncates).
#[derive(Debug)]
pub struct LocalFile {
    pub(crate) file: PathBuf,
    pub(crate) fp: Option<File>,
}

impl SoxFile for LocalFile {
    /// `File.length()`: 0 when the file does not exist.
    fn size(&self) -> i32 {
        std::fs::metadata(&self.file).map(|m| m.len() as i32).unwrap_or(0)
    }

    fn open(&mut self, mode: &str) -> Result<()> {
        let mode = if mode == "w" { "rw" } else { mode };
        let mut opts = OpenOptions::new();
        opts.read(true);
        match mode {
            "r" => {}
            "rw" | "rws" | "rwd" => {
                opts.write(true).create(true);
            }
            _ => {
                return Err(Error::illegal_argument(format!(
                    "Illegal mode \"{}\" must be one of \"r\", \"rw\", \"rws\", or \"rwd\"",
                    mode
                )))
            }
        }
        let fp = opts.open(&self.file).map_err(|e| Error::Java(file_not_found(&self.file, &e)))?;
        if fp.metadata().is_ok_and(|m| m.is_dir()) {
            return Err(Error::Java(Exception::new(
                "java.io.FileNotFoundException",
                format!("{} (Is a directory)", self.file.display()),
            )));
        }
        if mode.contains('w') {
            fp.set_len(0)?;
        }
        self.fp = Some(fp);
        Ok(())
    }

    fn read(&mut self, pos: i32, buf: &mut Buf, n: i32) -> Result<()> {
        let fp = self.fp.as_mut().ok_or_else(no_fp)?;
        fp.seek(SeekFrom::Start(pos.max(0) as u64))?;
        rd(buf.read_exact_from(fp, n.max(0) as usize))
    }

    fn write(&mut self, pos: i32, buf: &mut Buf, n: i32) -> Result<()> {
        let fp = self.fp.as_mut().ok_or_else(no_fp)?;
        fp.seek(SeekFrom::Start(pos.max(0) as u64))?;
        Ok(buf.write_n_to(fp, n.max(0) as usize)?)
    }

    fn close(&mut self) {
        // RandomAccessFile.close() of a plain file does not fail; dropping closes it
        self.fp = None;
    }
}

/// `SoxFile.MemoryFile`
#[derive(Debug)]
pub struct MemoryFile {
    pub(crate) b: SharedBuf,
}

impl SoxFile for MemoryFile {
    fn size(&self) -> i32 {
        lock(&self.b).size as i32
    }

    fn open(&mut self, mode: &str) -> Result<()> {
        let mut b = lock(&self.b);
        if mode.contains('w') {
            b.clear();
        }
        b.seek(0);
        Ok(())
    }

    /// `b.writeTo(buf.getOutputStream(), pos, n)`
    fn read(&mut self, pos: i32, buf: &mut Buf, n: i32) -> Result<()> {
        let b = lock(&self.b);
        if n > b.size as i32 {
            return Err(Error::io("len > internal buffer"));
        }
        let (pos, n) = (pos.max(0) as usize, n.max(0) as usize);
        match b.bytes.get(pos..pos + n) {
            Some(s) => {
                buf.write(s);
                Ok(())
            }
            None => Err(Error::Java(Exception::index_out_of_bounds(format!(
                "arraycopy: last source index {} out of bounds for byte[{}]",
                pos + n,
                b.bytes.len()
            )))),
        }
    }

    /// `b.seek(pos); b.readFrom(buf.getInputStream(), n)`
    fn write(&mut self, pos: i32, buf: &mut Buf, n: i32) -> Result<()> {
        let mut b = lock(&self.b);
        b.seek(pos.max(0) as usize);
        b.read_from(buf, n.max(0) as usize)?;
        Ok(())
    }

    fn close(&mut self) {}
}
