//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   19 May 09  Brian Frank  Move methods from sys_File_std.c
//
// Port of src/kits/sys/native/std/sys_FileStore_std.c
//
// The C natives hand the `FILE*` of the C library to Sedona code as an
// opaque `Obj`.  Here the Obj is a handle (an address at or above
// `HANDLE_BASE`, so it can never be mistaken for memory) into a table of
// `CFile`s, which model what the natives use of a stdio stream.
//

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

use crate::memory::HANDLE_BASE;
use crate::sedona::*;

//////////////////////////////////////////////////////////////////////////
// FILE
//////////////////////////////////////////////////////////////////////////

/// `EOF`
const EOF: i32 = -1;

/// Size of the stream buffer (what glibc allocates for a regular file).
const BUFSIZ: usize = 4096;

/// A stdio stream on a regular file: a port of the parts of glibc 2.36's
/// libio (fileops.c, genops.c) the natives use, as the static i686 build of
/// the reference VM runs them.  What Sedona code can observe of it is
/// modelled exactly: the shared 4096 byte stream buffer, which keeps read
/// data (so a read does not see what another handle wrote meanwhile) and
/// unflushed output, the sticky end-of-file and error indicators, the
/// cached file offset (`_offset`) with which a seek inside the buffered
/// block reuses the buffer, and the block aligned seeks and reads.
///
/// The buffer pointers of a `FILE` are indices into `buf` here; glibc's
/// NULL write pointers of a stream which has not written yet are
/// `write_null`.
pub struct CFile {
    file: File,
    /// _IO_NO_READS ("wb")
    no_reads: bool,
    /// _IO_NO_WRITES ("rb")
    no_writes: bool,
    /// _IO_IS_APPENDING ("a+b")
    appending: bool,
    /// _IO_buf_base .. _IO_buf_end (allocated when `allocated`)
    buf: Box<[u8; BUFSIZ]>,
    allocated: bool,
    read_base: usize,
    read_ptr: usize,
    read_end: usize,
    write_base: usize,
    write_ptr: usize,
    write_end: usize,
    /// the write pointers are still NULL
    write_null: bool,
    /// _IO_CURRENTLY_PUTTING
    putting: bool,
    /// _offset: the file offset of `read_end`, None for _IO_pos_BAD
    offset: Option<i64>,
    /// _IO_EOF_SEEN
    eof: bool,
    /// _IO_ERR_SEEN
    err: bool,
}

impl CFile {
    /// `fopen(name, mode)` for the modes the natives use: "rb", "wb",
    /// "r+b" and "a+b".
    pub fn fopen(name: &[u8], mode: &str) -> std::io::Result<CFile> {
        let mut opts = OpenOptions::new();
        let (no_reads, no_writes, appending) = match mode {
            "rb" => {
                opts.read(true);
                (false, true, false)
            }
            "wb" => {
                opts.write(true).create(true).truncate(true);
                (true, false, false)
            }
            "r+b" => {
                opts.read(true).write(true);
                (false, false, false)
            }
            "a+b" => {
                opts.read(true).append(true).create(true);
                (false, false, true)
            }
            _ => return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput)),
        };
        let file = opts.open(path(name))?;
        Ok(CFile {
            file,
            no_reads,
            no_writes,
            appending,
            buf: Box::new([0; BUFSIZ]),
            allocated: false,
            read_base: 0,
            read_ptr: 0,
            read_end: 0,
            write_base: 0,
            write_ptr: 0,
            write_end: 0,
            write_null: true,
            putting: false,
            offset: None,
            eof: false,
            err: false,
        })
    }

    //////////////////////////////////////////////////////////////////////
    // system calls (_IO_SYSREAD, _IO_SYSWRITE, _IO_SYSSEEK)
    //////////////////////////////////////////////////////////////////////

    /// `_IO_file_read`: one read(2); -1 on error
    fn sys_read(&mut self, at: Target, len: usize, user: &mut [u8]) -> isize {
        let dst = match at {
            Target::Buf(i) => &mut self.buf[i..i + len],
            Target::User(i) => &mut user[i..i + len],
        };
        loop {
            match self.file.read(dst) {
                Ok(n) => return n as isize,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return -1,
            }
        }
    }

    /// `_IO_new_file_write`: write(2) until done or an error
    fn sys_write(&mut self, data: &[u8]) -> usize {
        let mut n = 0;
        while n < data.len() {
            match self.file.write(&data[n..]) {
                Ok(0) => {
                    self.err = true;
                    break;
                }
                Ok(count) => n += count,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => {
                    self.err = true;
                    break;
                }
            }
        }
        if let Some(off) = self.offset.as_mut() {
            *off += n as i64;
        }
        n
    }

    /// lseek(2); -1 on error
    fn sys_seek(&mut self, pos: SeekFrom) -> i64 {
        match self.file.seek(pos) {
            Ok(p) => p as i64,
            Err(_) => -1,
        }
    }

    //////////////////////////////////////////////////////////////////////
    // libio internals
    //////////////////////////////////////////////////////////////////////

    fn setg_empty(&mut self) {
        self.read_base = 0;
        self.read_ptr = 0;
        self.read_end = 0;
    }

    fn setp_empty(&mut self) {
        self.write_base = 0;
        self.write_ptr = 0;
        self.write_end = 0;
        self.write_null = false;
    }

    /// `new_do_write(fp, data, to_do)`: `data` is the pending output in
    /// the buffer (None) or the caller's bytes
    fn new_do_write(&mut self, data: Option<&[u8]>) -> usize {
        if self.appending {
            self.offset = None;
        } else if self.read_end != self.write_base {
            let delta = self.write_base as i64 - self.read_end as i64;
            let new_pos = self.sys_seek(SeekFrom::Current(delta));
            if new_pos < 0 {
                return 0;
            }
            self.offset = Some(new_pos);
        }
        let count = match data {
            Some(d) => self.sys_write(d),
            None => {
                let pending = self.buf[self.write_base..self.write_ptr].to_vec();
                self.sys_write(&pending)
            }
        };
        self.setg_empty();
        self.write_base = 0;
        self.write_ptr = 0;
        self.write_end = BUFSIZ;
        count
    }

    /// `_IO_do_flush(fp)`: 0, or EOF
    fn do_flush(&mut self) -> i32 {
        let to_do = self.write_ptr - self.write_base;
        if to_do == 0 || self.new_do_write(None) == to_do {
            0
        } else {
            EOF
        }
    }

    /// `_IO_new_file_overflow(f, ch)`; `ch` None is EOF
    fn overflow(&mut self, ch: Option<u8>) -> i32 {
        if self.no_writes {
            self.err = true;
            return EOF;
        }
        // if currently reading or no buffer allocated
        if !self.putting || self.write_null {
            if self.write_null {
                self.allocated = true;
                self.setg_empty();
            }
            // otherwise must be currently reading: slide a fully read
            // buffer, else write from the read position on
            if self.read_ptr == BUFSIZ {
                self.read_ptr = 0;
                self.read_end = 0;
            }
            self.write_ptr = self.read_ptr;
            self.write_base = self.write_ptr;
            self.write_end = BUFSIZ;
            self.write_null = false;
            self.read_base = self.read_end;
            self.read_ptr = self.read_end;
            self.putting = true;
        }
        let Some(ch) = ch else {
            return self.do_flush();
        };
        if self.write_ptr == BUFSIZ && self.do_flush() == EOF {
            return EOF;
        }
        self.buf[self.write_ptr] = ch;
        self.write_ptr += 1;
        ch as i32
    }

    /// `_IO_switch_to_get_mode(fp)`
    fn switch_to_get_mode(&mut self) -> i32 {
        if self.write_ptr > self.write_base && self.overflow(None) == EOF {
            return EOF;
        }
        self.read_base = 0;
        if self.write_ptr > self.read_end {
            self.read_end = self.write_ptr;
        }
        self.read_ptr = self.write_ptr;
        self.write_base = self.read_ptr;
        self.write_end = self.read_ptr;
        self.putting = false;
        0
    }

    /// `_IO_new_file_underflow(fp)`: the next byte (not consumed), or EOF
    fn file_underflow(&mut self) -> i32 {
        // C99 requires EOF to be "sticky"
        if self.eof {
            return EOF;
        }
        if self.no_reads {
            self.err = true;
            return EOF;
        }
        if self.read_ptr < self.read_end {
            return self.buf[self.read_ptr] as i32;
        }
        self.allocated = true;
        self.switch_to_get_mode();
        self.read_base = 0;
        self.read_ptr = 0;
        self.read_end = 0;
        self.write_base = 0;
        self.write_ptr = 0;
        self.write_end = 0;
        self.write_null = false;
        let mut count = self.sys_read(Target::Buf(0), BUFSIZ, &mut []);
        if count <= 0 {
            if count == 0 {
                self.eof = true;
            } else {
                self.err = true;
                count = 0;
            }
        }
        self.read_end += count as usize;
        if count == 0 {
            self.offset = None;
            return EOF;
        }
        if let Some(off) = self.offset.as_mut() {
            *off += count as i64;
        }
        self.buf[self.read_ptr] as i32
    }

    /// `__underflow(fp)`
    fn underflow(&mut self) -> i32 {
        if self.putting && self.switch_to_get_mode() == EOF {
            return EOF;
        }
        if self.read_ptr < self.read_end {
            return self.buf[self.read_ptr] as i32;
        }
        self.file_underflow()
    }

    //////////////////////////////////////////////////////////////////////
    // stdio
    //////////////////////////////////////////////////////////////////////

    /// `fflush(fp)` (`_IO_new_file_sync`): 0, or EOF on a write error
    pub fn fflush(&mut self) -> i32 {
        let mut retval = 0;
        if self.write_ptr > self.write_base && self.do_flush() != 0 {
            return EOF;
        }
        let delta = self.read_ptr as i64 - self.read_end as i64;
        if delta != 0 {
            if self.sys_seek(SeekFrom::Current(delta)) >= 0 {
                self.read_end = self.read_ptr;
            } else {
                retval = EOF;
            }
        }
        if retval != EOF {
            self.offset = None;
        }
        retval
    }

    /// `fgetc(fp)`
    pub fn fgetc(&mut self) -> i32 {
        if self.read_ptr < self.read_end {
            let c = self.buf[self.read_ptr];
            self.read_ptr += 1;
            return c as i32;
        }
        // __uflow
        if self.putting && self.switch_to_get_mode() == EOF {
            return EOF;
        }
        if self.read_ptr < self.read_end {
            let c = self.buf[self.read_ptr];
            self.read_ptr += 1;
            return c as i32;
        }
        if self.file_underflow() == EOF {
            return EOF;
        }
        let c = self.buf[self.read_ptr];
        self.read_ptr += 1;
        c as i32
    }

    /// `fread(buf, 1, buf.len(), fp)` (`_IO_file_xsgetn`)
    pub fn fread(&mut self, data: &mut [u8]) -> usize {
        if data.is_empty() {
            return 0;
        }
        self.allocated = true;
        let mut want = data.len();
        let mut s = 0;
        while want > 0 {
            let have = self.read_end - self.read_ptr;
            if want <= have {
                data[s..s + want].copy_from_slice(&self.buf[self.read_ptr..self.read_ptr + want]);
                self.read_ptr += want;
                want = 0;
            } else {
                if have > 0 {
                    data[s..s + have].copy_from_slice(&self.buf[self.read_ptr..self.read_end]);
                    s += have;
                    want -= have;
                    self.read_ptr += have;
                }
                // less than a buffer wanted: underflow and repeat the copy;
                // otherwise read whole blocks directly into the caller's
                // buffer (dropping any unflushed output, as glibc does)
                if want < BUFSIZ {
                    if self.underflow() == EOF {
                        break;
                    }
                    continue;
                }
                self.setg_empty();
                self.setp_empty();
                let count = want - want % BUFSIZ;
                let count = self.sys_read(Target::User(s), count, data);
                if count <= 0 {
                    if count == 0 {
                        self.eof = true;
                    } else {
                        self.err = true;
                    }
                    break;
                }
                s += count as usize;
                want -= count as usize;
                if let Some(off) = self.offset.as_mut() {
                    *off += count as i64;
                }
            }
        }
        data.len() - want
    }

    /// `fputc(b, fp)`: the byte written, or EOF
    pub fn fputc(&mut self, b: i32) -> i32 {
        let ch = b as u8;
        if self.write_ptr < self.write_end {
            self.buf[self.write_ptr] = ch;
            self.write_ptr += 1;
            return ch as i32;
        }
        self.overflow(Some(ch))
    }

    /// `fwrite(buf, 1, buf.len(), fp)` (`_IO_new_file_xsputn`)
    pub fn fwrite(&mut self, data: &[u8]) -> usize {
        let n = data.len();
        if n == 0 {
            return 0;
        }
        let mut to_do = n;
        let mut s = 0;
        // first fill the space available in the buffer
        let count = (self.write_end - self.write_ptr).min(to_do);
        if count > 0 {
            self.buf[self.write_ptr..self.write_ptr + count].copy_from_slice(&data[..count]);
            self.write_ptr += count;
            s += count;
            to_do -= count;
        }
        if to_do > 0 {
            // next flush the (full) buffer
            if self.overflow(None) == EOF {
                // fwrite returns the count when xsputn returns EOF
                return if to_do == 0 { n } else { n - to_do };
            }
            // try to maintain alignment: write a whole number of blocks
            let do_write = to_do - to_do % BUFSIZ;
            if do_write > 0 {
                let count = self.new_do_write(Some(&data[s..s + do_write]));
                to_do -= count;
                if count < do_write {
                    return n - to_do;
                }
                s += do_write;
            }
            // now write out the remainder (_IO_default_xsputn)
            while to_do > 0 {
                let count = (self.write_end - self.write_ptr).min(to_do);
                self.buf[self.write_ptr..self.write_ptr + count].copy_from_slice(&data[s..s + count]);
                self.write_ptr += count;
                s += count;
                to_do -= count;
                if to_do == 0 || self.overflow(Some(data[s])) == EOF {
                    break;
                }
                s += 1;
                to_do -= 1;
            }
        }
        n - to_do
    }

    /// `ftell(fp)` (`do_ftell`)
    pub fn ftell(&mut self) -> i64 {
        let mut offset: i64 = 0;
        if self.allocated {
            let unflushed_writes = self.write_ptr > self.write_base;
            if unflushed_writes && self.appending {
                // seek to the end and record it (glibc does the same)
                let end = self.sys_seek(SeekFrom::End(0));
                if end < 0 {
                    return -1;
                }
                self.offset = Some(end);
            }
            if !unflushed_writes {
                offset -= (self.read_end - self.read_ptr) as i64;
            } else if self.appending {
                offset += (self.write_ptr - self.write_base) as i64;
            } else {
                offset += self.write_ptr as i64 - self.read_end as i64;
            }
        }
        let result = match self.offset {
            Some(off) => off,
            None => self.sys_seek(SeekFrom::Current(0)),
        };
        if result < 0 {
            return -1;
        }
        let result = result + offset;
        if result < 0 { -1 } else { result }
    }

    /// `fseek(fp, pos, SEEK_SET)` (`_IO_new_file_seekoff`): 0, or -1
    pub fn fseek(&mut self, pos: i64) -> i32 {
        // the offset of the underlying file must be exact
        let must_be_exact = self.read_base == self.read_end && self.write_base == self.write_ptr;
        let was_writing = self.write_ptr > self.write_base || self.putting;
        if was_writing && self.switch_to_get_mode() != 0 {
            return -1;
        }
        if !self.allocated {
            self.allocated = true;
            self.setp_empty();
            self.setg_empty();
        }
        // if the destination is within the current buffer, optimize
        if let Some(off) = self.offset {
            let start_offset = off - self.read_end as i64;
            if pos >= start_offset && pos < off {
                self.read_base = 0;
                self.read_ptr = (pos - start_offset) as usize;
                self.setp_empty();
                self.eof = false;
                // resync the kernel's offset
                self.sys_seek(SeekFrom::Start(off as u64));
                return 0;
            }
        }
        if pos < 0 {
            // lseek(2) fails with EINVAL
            return -1;
        }
        if !self.no_reads {
            // try to seek to a block boundary, to improve kernel page management
            let mut new_offset = pos & !(BUFSIZ as i64 - 1);
            let mut delta = (pos - new_offset) as usize;
            if delta > BUFSIZ {
                new_offset = pos;
                delta = 0;
            }
            let result = self.sys_seek(SeekFrom::Start(new_offset as u64));
            if result < 0 {
                return -1;
            }
            let count = if delta == 0 {
                0
            } else {
                let len = if must_be_exact { delta } else { BUFSIZ };
                let count = self.sys_read(Target::Buf(0), len, &mut []);
                if count < delta as isize {
                    // we weren't allowed to read, but try to seek the remainder
                    let rest = if count < 0 { delta as i64 } else { delta as i64 - count as i64 };
                    return self.dumb_seek(SeekFrom::Current(rest));
                }
                count as usize
            };
            self.read_base = 0;
            self.read_ptr = delta;
            self.read_end = count;
            self.setp_empty();
            self.offset = Some(result + count as i64);
            self.eof = false;
            return 0;
        }
        self.dumb_seek(SeekFrom::Start(pos as u64))
    }

    /// the `dumb:` part of `_IO_new_file_seekoff`
    fn dumb_seek(&mut self, pos: SeekFrom) -> i32 {
        let result = self.sys_seek(pos);
        if result < 0 {
            return -1;
        }
        self.eof = false;
        self.offset = Some(result);
        self.setg_empty();
        self.setp_empty();
        0
    }

    /// `feof(fp)`
    pub fn feof(&self) -> bool {
        self.eof
    }

    /// `ferror(fp)`
    pub fn ferror(&self) -> bool {
        self.err
    }

    /// `fsync(fileno(fp))`
    pub fn fsync(&mut self) {
        let _ = self.file.sync_all();
    }

    /// `fclose(fp)`: 0, or EOF if buffered output could not be written
    pub fn fclose(mut self) -> i32 {
        let r = if !self.no_writes && self.putting { self.do_flush() } else { 0 };
        // nothing left for Drop to do
        self.write_ptr = self.write_base;
        r
    }
}

/// Where `sys_read` puts the bytes: the stream buffer or the caller's.
#[derive(Clone, Copy)]
enum Target {
    Buf(usize),
    User(usize),
}

/// A stream which is still open when the VM goes away is flushed, as the
/// C library does for all open streams when the process exits
/// (`_IO_flush_all`).
impl Drop for CFile {
    fn drop(&mut self) {
        if self.write_ptr > self.write_base {
            self.overflow(None);
        }
    }
}

/// The open files, indexed by handle.
#[derive(Default)]
pub struct FileTable {
    files: Vec<Option<CFile>>,
}

impl FileTable {
    fn add(&mut self, file: CFile) -> u32 {
        let index = match self.files.iter().position(|f| f.is_none()) {
            Some(i) => {
                self.files[i] = Some(file);
                i
            }
            None => {
                self.files.push(Some(file));
                self.files.len() - 1
            }
        };
        HANDLE_BASE + index as u32
    }

    fn get(&mut self, fp: u32) -> Option<&mut CFile> {
        self.files.get_mut(fp.checked_sub(HANDLE_BASE)? as usize)?.as_mut()
    }

    fn take(&mut self, fp: u32) -> Option<CFile> {
        self.files.get_mut(fp.checked_sub(HANDLE_BASE)? as usize)?.take()
    }
}

/// A C file name as a host path.
fn path(name: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(name))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(name).into_owned())
    }
}

/// `stat(name, &statBuf) == 0`
fn exists(name: &[u8]) -> bool {
    std::fs::metadata(path(name)).is_ok()
}

/// `remove(name) == 0`: unlink for files, rmdir for directories
fn remove(name: &[u8]) -> bool {
    let p = path(name);
    match std::fs::symlink_metadata(&p) {
        Ok(md) if md.is_dir() => std::fs::remove_dir(&p).is_ok(),
        _ => std::fs::remove_file(&p).is_ok(),
    }
}

/// The `fp` argument of a native: None for NULL (which the natives sanity
/// check) and for anything which is not an open file (a wild pointer in C).
fn fp(vm: &mut SedonaVm, params: usize) -> Option<&mut CFile> {
    let handle = vm.param(params, 0);
    vm.sys.files.get(handle)
}

//////////////////////////////////////////////////////////////////////////
// Natives
//////////////////////////////////////////////////////////////////////////

// int FileStore.doSize(Str name)
pub fn sys_file_store_do_size(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // The FileStore API indicates that this native call should not
    // cause the file to be opened. We'll do our best.
    let name = vm.param(params, 0);
    if name == 0 {
        return NEG_ONE_CELL;
    }
    let name = vm.mem.cstr_vec(name);

    // _POSIX_SOURCE variant: stat.  The i386 build has a 32-bit off_t:
    // glibc's stat() fails with EOVERFLOW for a size above 2^31-1.
    match std::fs::metadata(path(&name)) {
        Ok(md) if md.len() <= i32::MAX as u64 => ival_cell(md.len() as i32),
        _ => NEG_ONE_CELL,
    }
}

// Obj FileStore.doOpen(Str name, Str mode)
pub fn sys_file_store_do_open(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let name = vm.param(params, 0);
    let mode = vm.param(params, 1);

    // sanity check arguments
    if name == 0 || mode == 0 {
        return NULL_CELL;
    }
    let name = vm.mem.cstr_vec(name);
    let mode = vm.mem.cstr_vec(mode);

    // sanity check mode (mode[1] != '\0'; an empty mode would read past
    // its terminator in C)
    if mode.len() != 1 {
        return NULL_CELL;
    }
    let fopen_mode = match mode[0] {
        b'm' => {
            // create file in case it doesn't exist yet
            if CFile::fopen(&name, "a+b").is_err() {
                return NULL_CELL;
            }
            "r+b"
        }
        b'r' => "rb",
        b'w' => "wb",
        _ => return NULL_CELL,
    };

    //
    // If opening for writing: Create directories if they don't exist
    //
    if mode[0] == b'm' || mode[0] == b'w' {
        // Find first path sep (either type) skipping leading sep if any
        let find_sep = |from: usize| {
            let rest = &name[from..];
            rest.iter().position(|&c| c == b'/').or_else(|| rest.iter().position(|&c| c == b'\\')).map(|i| from + i)
        };
        let mut sep = find_sep(0);

        // If so, step through dir string and try to create dir(s)
        while let Some(i) = sep {
            // create dir (should be NOP if dir exists)
            let _ = std::fs::create_dir(path(&name[..i]));

            // find next path sep
            sep = find_sep(i + 1);
        }
    }

    match CFile::fopen(&name, fopen_mode) {
        Ok(file) => aval_cell(vm.sys.files.add(file)),
        Err(e) => {
            // DIAG
            // the Linux errno and glibc text the i686 build prints
            let errno = crate::errno::linux_errno(e.raw_os_error().unwrap_or(0));
            let mut msg = b"fopen('".to_vec();
            msg.extend_from_slice(&name);
            msg.extend_from_slice(format!("', '{}') failed, errno={} ({})\n", fopen_mode, errno, strerror(&e)).as_bytes());
            vm.print(&msg);
            NULL_CELL
        }
    }
}

/// `strerror(errno)` as glibc words it.
fn strerror(e: &std::io::Error) -> String {
    crate::errno::io_strerror(e)
}

// int FileStore.doRead(Obj)
pub fn sys_file_store_do_read(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // sanity check arguments. FileStore requires -1 return value on error/eof.
    match fp(vm, params) {
        Some(fp) => ival_cell(fp.fgetc()),
        None => NEG_ONE_CELL,
    }
}

// int FileStore.doReadBytes(Obj, byte[], int, int)
pub fn sys_file_store_do_read_bytes(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let buf = vm.param(params, 1).wrapping_add(vm.param(params, 2));
    // fread's size_t count
    let len = vm.param(params, 3) as usize;
    let handle = vm.param(params, 0);

    // sanity check arguments. FileStream requires -1 on eof/error.
    let Some(fp) = vm.sys.files.get(handle) else {
        return NEG_ONE_CELL;
    };
    if fp.feof() || fp.ferror() {
        return NEG_ONE_CELL;
    }

    match vm.mem.slice_mut(buf, len) {
        Some(mem) => ival_cell(fp.fread(mem) as i32),
        None => {
            vm.mem.set_fault(buf);
            ZERO_CELL
        }
    }
}

// bool FileStore.doWrite(Obj, int)
pub fn sys_file_store_do_write(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let b = vm.param_i(params, 1);

    // sanity check arguments
    let Some(fp) = fp(vm, params) else {
        return NEG_ONE_CELL;
    };

    let r = fp.fputc(b);

    if r == b { TRUE_CELL } else { FALSE_CELL }
}

// bool FileStore.doWriteBytes(Obj, byte[], int, int)
pub fn sys_file_store_do_write_bytes(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let buf = vm.param(params, 1).wrapping_add(vm.param(params, 2));
    let len = vm.param_i(params, 3);
    let handle = vm.param(params, 0);

    // sanity check arguments
    let Some(fp) = vm.sys.files.get(handle) else {
        return NEG_ONE_CELL;
    };

    // fwrite's size_t count: a negative int is a huge one, which faults
    let r = match vm.mem.slice(buf, len as u32 as usize) {
        Some(mem) => fp.fwrite(mem) as i32,
        None => {
            vm.mem.set_fault(buf);
            0
        }
    };

    if r == len { TRUE_CELL } else { FALSE_CELL }
}

// int FileStore.doTell(Obj)
pub fn sys_file_store_do_tell(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // sanity check arguments
    match fp(vm, params) {
        Some(fp) => ival_cell(fp.ftell() as i32),
        None => NEG_ONE_CELL,
    }
}

// bool FileStore.doSeek(Obj, int)
pub fn sys_file_store_do_seek(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let pos = vm.param_i(params, 1);

    // sanity check arguments
    let Some(fp) = fp(vm, params) else {
        return NEG_ONE_CELL;
    };

    let r = fp.fseek(pos as i64);

    if r == 0 { TRUE_CELL } else { FALSE_CELL }
}

// void FileStore.doFlush(Obj)
pub fn sys_file_store_do_flush(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // sanity check arguments
    let Some(fp) = fp(vm, params) else {
        return NEG_ONE_CELL;
    };

    fp.fflush();

    NULL_CELL
}

// void FileStore.doFsync(Obj)
pub fn sys_file_store_do_fsync(vm: &mut SedonaVm, params: usize) -> NativeResult {
    // sanity check arguments
    let Some(fp) = fp(vm, params) else {
        return NEG_ONE_CELL;
    };

    fp.fflush();

    // (the C code follows the fsync with a system wide sync())
    fp.fsync();

    NULL_CELL
}

// bool FileStore.doClose(Obj)
pub fn sys_file_store_do_close(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let handle = vm.param(params, 0);

    // sanity check arguments
    let Some(fp) = vm.sys.files.take(handle) else {
        return NEG_ONE_CELL;
    };

    if fp.fclose() != 0 {
        vm.print(b"ERROR: Cannot close file\n");
        return FALSE_CELL;
    }

    TRUE_CELL
}

/// A file name argument the C code passes straight to stat()/rename()/
/// remove(): None for NULL, for which those calls fail with EFAULT.
fn c_name(vm: &mut SedonaVm, addr: u32) -> Option<Vec<u8>> {
    if addr == 0 {
        None
    } else {
        Some(vm.mem.cstr_vec(addr))
    }
}

// static bool FileStore.rename(Str from, Str to)
pub fn sys_file_store_rename(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let from = c_name(vm, vm.param(params, 0));
    let to = c_name(vm, vm.param(params, 1));

    if let Some(to) = &to {
        if exists(to) && !remove(to) {
            return FALSE_CELL;
        }
    }

    let (Some(from), Some(to)) = (from, to) else {
        // rename(NULL, ..) / rename(.., NULL): EFAULT
        return FALSE_CELL;
    };
    let r = std::fs::rename(path(&from), path(&to));
    if r.is_ok() { TRUE_CELL } else { FALSE_CELL }
}

// static bool FileStore.remove(Str filename)
pub fn sys_file_store_remove(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let filename = c_name(vm, vm.param(params, 0));

    let mut ret = TRUE_CELL;

    // stat(NULL) fails (EFAULT), so a null name is "removed"
    if let Some(filename) = filename {
        if exists(&filename) && !remove(&filename) {
            ret = FALSE_CELL;
        }
    }

    ret
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("svm-cfile-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn bytes(p: &std::path::Path) -> Vec<u8> {
        p.to_str().unwrap().as_bytes().to_vec()
    }

    #[test]
    fn write_is_buffered_until_flush() {
        let dir = temp_dir("buffered");
        let p = dir.join("a.bin");
        let name = bytes(&p);
        let mut f = CFile::fopen(&name, "wb").unwrap();
        assert_eq!(f.fputc(0x141), 0x41);
        assert_eq!(f.fwrite(b"bc"), 2);
        assert_eq!(f.ftell(), 3);
        // nothing on disk yet, as with stdio
        assert_eq!(std::fs::metadata(&p).unwrap().len(), 0);
        assert_eq!(f.fflush(), 0);
        assert_eq!(std::fs::read(&p).unwrap(), b"Abc");
        // reading a write-only stream fails and sets the error indicator
        assert_eq!(f.fgetc(), EOF);
        assert!(f.ferror());
        assert_eq!(f.fclose(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn read_seek_tell_eof() {
        let dir = temp_dir("read");
        let p = dir.join("a.bin");
        std::fs::write(&p, b"hello").unwrap();
        let name = bytes(&p);
        let mut f = CFile::fopen(&name, "rb").unwrap();
        assert_eq!(f.fgetc(), b'h' as i32);
        let mut buf = [0u8; 10];
        assert_eq!(f.fread(&mut buf), 4);
        assert_eq!(&buf[..4], b"ello");
        assert!(f.feof());
        assert_eq!(f.fgetc(), EOF);
        assert_eq!(f.ftell(), 5);
        assert_eq!(f.fseek(1), 0);
        assert!(!f.feof());
        assert_eq!(f.fgetc(), b'e' as i32);
        assert_eq!(f.fseek(-1), -1);
        // writing a read-only stream fails
        assert_eq!(f.fputc(1), EOF);
        assert_eq!(f.fwrite(b"x"), 0);
        assert!(f.ferror());
        assert_eq!(f.fclose(), 0);
        assert_eq!(std::fs::read(&p).unwrap(), b"hello");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn update_mode_reads_back_buffered_writes() {
        let dir = temp_dir("update");
        let p = dir.join("a.bin");
        let name = bytes(&p);
        assert!(CFile::fopen(&name, "r+b").is_err());
        assert_eq!(CFile::fopen(&name, "a+b").unwrap().fclose(), 0);
        let mut f = CFile::fopen(&name, "r+b").unwrap();
        assert_eq!(f.fwrite(b"0123456789"), 10);
        assert_eq!(f.fseek(2), 0);
        assert_eq!(f.fgetc(), b'2' as i32);
        assert_eq!(f.fseek(4), 0);
        assert_eq!(f.fputc(b'x' as i32), b'x' as i32);
        assert_eq!(f.ftell(), 5);
        assert_eq!(f.fclose(), 0);
        assert_eq!(std::fs::read(&p).unwrap(), b"0123x56789");
        // "wb" truncates
        assert_eq!(CFile::fopen(&name, "wb").unwrap().fclose(), 0);
        assert_eq!(std::fs::read(&p).unwrap(), b"");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dropped_stream_is_flushed() {
        let dir = temp_dir("drop");
        let p = dir.join("a.bin");
        let mut f = CFile::fopen(&bytes(&p), "wb").unwrap();
        assert_eq!(f.fwrite(b"abc"), 3);
        assert_eq!(std::fs::metadata(&p).unwrap().len(), 0);
        drop(f);
        assert_eq!(std::fs::read(&p).unwrap(), b"abc");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn large_writes_spill() {
        let dir = temp_dir("spill");
        let p = dir.join("a.bin");
        let mut f = CFile::fopen(&bytes(&p), "wb").unwrap();
        // glibc writes the whole blocks and buffers the rest
        assert_eq!(f.fwrite(&[7u8; 5000]), 5000);
        assert_eq!(std::fs::metadata(&p).unwrap().len(), 4096);
        assert_eq!(f.ftell(), 5000);
        assert_eq!(f.fclose(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn remove_and_exists() {
        let dir = temp_dir("remove");
        let p = dir.join("a.bin");
        let sub = dir.join("sub");
        std::fs::write(&p, b"x").unwrap();
        std::fs::create_dir(&sub).unwrap();
        assert!(exists(&bytes(&p)));
        assert!(remove(&bytes(&p)));
        assert!(!exists(&bytes(&p)));
        assert!(!remove(&bytes(&p)));
        assert!(remove(&bytes(&sub)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_table_handles() {
        let dir = temp_dir("table");
        let name = bytes(&dir.join("a.bin"));
        let mut t = FileTable::default();
        let a = t.add(CFile::fopen(&name, "wb").unwrap());
        let b = t.add(CFile::fopen(&name, "rb").unwrap());
        assert_eq!(a, HANDLE_BASE);
        assert_ne!(a, b);
        assert!(t.get(a).is_some());
        assert!(t.get(0).is_none());
        assert!(t.get(b + 1).is_none());
        assert!(t.take(a).is_some());
        assert!(t.get(a).is_none());
        // slots are reused
        assert_eq!(t.add(CFile::fopen(&name, "rb").unwrap()), a);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn vm() -> SedonaVm {
        SedonaVm::new(&[0; 64], crate::nativetable::NativeTable::new(), Box::new(std::io::sink()))
    }

    #[test]
    fn rename_and_remove_with_null_names() {
        let dir = temp_dir("nullname");
        let p = dir.join("x.bin");
        std::fs::write(&p, b"x").unwrap();
        let mut vm = vm();
        let name = vm.new_cstr(&bytes(&p));
        // remove(NULL): stat fails with EFAULT, nothing to remove
        vm.stack[0] = 0;
        assert_eq!(sys_file_store_remove(&mut vm, 0), TRUE_CELL);
        // rename(from, NULL): EFAULT
        vm.stack[0] = name;
        vm.stack[1] = 0;
        assert_eq!(sys_file_store_rename(&mut vm, 0), FALSE_CELL);
        assert!(p.exists());
        // rename(NULL, to): `to` is removed first, then rename fails
        vm.stack[0] = 0;
        vm.stack[1] = name;
        assert_eq!(sys_file_store_rename(&mut vm, 0), FALSE_CELL);
        assert!(!p.exists());
        assert_eq!(vm.mem.fault, None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn zero_length_transfers_ignore_the_buffer() {
        let dir = temp_dir("zerolen");
        let p = dir.join("a.bin");
        std::fs::write(&p, b"abcd").unwrap();
        let mut vm = vm();
        let mut f = CFile::fopen(&bytes(&p), "rb").unwrap();
        // fwrite of nothing on a read-only stream does not set the error
        assert_eq!(f.fwrite(&[]), 0);
        assert!(!f.ferror());
        let h = vm.sys.files.add(f);
        // doWriteBytes(fp, null, 0, 0) and doReadBytes(fp, null, 0, 0)
        vm.stack[..4].copy_from_slice(&[h, 0, 0, 0]);
        assert_eq!(sys_file_store_do_write_bytes(&mut vm, 0), TRUE_CELL);
        assert_eq!(vm.mem.fault, None);
        let buf = vm.mem.malloc(4);
        vm.stack[..4].copy_from_slice(&[h, buf, 0, 4]);
        assert_eq!(sys_file_store_do_read_bytes(&mut vm, 0), 4);
        assert_eq!(vm.mem.slice(buf, 4).unwrap(), b"abcd");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Expectations from the same sequence of stdio calls in an i686
    /// glibc 2.36 program run under qemu-i386 (as the reference VM).
    #[test]
    fn behaves_like_glibc_stdio() {
        let dir = temp_dir("glibc");
        let n = |f: &str| bytes(&dir.join(f));
        let c = |ch: u8| ch as i32;

        // a buffered reader does not see another handle's write
        std::fs::write(dir.join("a.txt"), b"abc").unwrap();
        let mut h1 = CFile::fopen(&n("a.txt"), "rb").unwrap();
        assert_eq!(h1.fgetc(), c(b'a'));
        let mut h2 = CFile::fopen(&n("a.txt"), "r+b").unwrap();
        assert_eq!(h2.fseek(1), 0);
        assert_eq!(h2.fputc(c(b'X')), c(b'X'));
        assert_eq!(h2.fflush(), 0);
        assert_eq!(h1.fgetc(), c(b'b'));
        assert_eq!(h1.ftell(), 2);
        // the offset is not known after fopen, so this seek re-reads
        assert_eq!(h1.fseek(0), 0);
        assert_eq!(h1.fgetc(), c(b'a'));
        assert_eq!(h1.fgetc(), c(b'X'));
        drop((h1, h2));

        // end of file is sticky until a seek
        std::fs::write(dir.join("b.txt"), b"abc").unwrap();
        let mut h1 = CFile::fopen(&n("b.txt"), "rb").unwrap();
        for ch in b"abc" {
            assert_eq!(h1.fgetc(), c(*ch));
        }
        assert_eq!(h1.fgetc(), EOF);
        let mut h2 = CFile::fopen(&n("b.txt"), "r+b").unwrap();
        assert_eq!(h2.fseek(3), 0);
        assert_eq!(h2.fputc(c(b'd')), c(b'd'));
        assert_eq!(h2.fflush(), 0);
        assert_eq!(h1.fgetc(), EOF);
        assert!(h1.feof());
        assert_eq!(h1.fread(&mut [0; 8]), 0);
        assert_eq!(h1.fseek(3), 0);
        assert_eq!(h1.fgetc(), c(b'd'));
        assert!(!h1.feof());
        drop((h1, h2));

        // a seek within the buffered block (offset known) reuses it
        let data: Vec<u8> = (0..10000).map(|i| b'a' + (i % 26) as u8).collect();
        std::fs::write(dir.join("d.txt"), &data).unwrap();
        let mut h1 = CFile::fopen(&n("d.txt"), "rb").unwrap();
        assert_eq!(h1.fseek(5000), 0);
        let mut h2 = CFile::fopen(&n("d.txt"), "r+b").unwrap();
        assert_eq!(h2.fseek(5001), 0);
        assert_eq!(h2.fputc(c(b'#')), c(b'#'));
        assert_eq!(h2.fseek(8200), 0);
        assert_eq!(h2.fputc(c(b'#')), c(b'#'));
        assert_eq!(h2.fflush(), 0);
        assert_eq!(h1.fgetc(), c(b'i'));
        assert_eq!(h1.fgetc(), c(b'#'));
        assert_eq!(h1.ftell(), 5002);
        assert_eq!(h1.fseek(8199), 0);
        assert_eq!(h1.fgetc(), c(b'j'));
        assert_eq!(h1.fgetc(), c(b'#'));
        // ... and a stale one: h1's block was read before this write
        assert_eq!(h2.fseek(5002), 0);
        assert_eq!(h2.fputc(c(b'%')), c(b'%'));
        assert_eq!(h2.fflush(), 0);
        assert_eq!(h1.fseek(5002), 0);
        assert_eq!(h1.fgetc(), c(b'k'));
        drop((h1, h2));

        // large reads go straight to the caller's buffer
        let mut h1 = CFile::fopen(&n("d.txt"), "rb").unwrap();
        let mut big = vec![0u8; 9000];
        assert_eq!(h1.fgetc(), c(b'a'));
        assert_eq!(h1.fread(&mut big), 9000);
        assert_eq!(big[8999], b'e');
        assert_eq!(h1.ftell(), 9001);
        assert_eq!(h1.fread(&mut big), 999);
        assert!(h1.feof());
        drop(h1);

        // read, then write on an update stream
        std::fs::write(dir.join("e.txt"), b"abcdef").unwrap();
        let mut h1 = CFile::fopen(&n("e.txt"), "r+b").unwrap();
        assert_eq!(h1.fgetc(), c(b'a'));
        assert_eq!(h1.fputc(c(b'Z')), c(b'Z'));
        assert_eq!(h1.ftell(), 2);
        assert_eq!(h1.fclose(), 0);
        assert_eq!(std::fs::read(dir.join("e.txt")).unwrap(), b"aZcdef");

        // write, read back without a flush, seek around
        std::fs::write(dir.join("s.bin"), [0u8; 5000]).unwrap();
        let mut f = CFile::fopen(&n("s.bin"), "r+b").unwrap();
        assert_eq!(f.fputc(c(b'A')), c(b'A'));
        assert_eq!(f.fgetc(), 0);
        assert_eq!(f.ftell(), 2);
        assert_eq!(f.fseek(0), 0);
        assert_eq!(f.fgetc(), c(b'A'));
        assert_eq!(f.ftell(), 1);
        assert_eq!(f.fseek(4999), 0);
        assert_eq!(f.fgetc(), 0);
        assert_eq!(f.fgetc(), EOF);
        assert!(f.feof());
        assert_eq!(f.fflush(), 0);
        assert_eq!(f.ftell(), 5000);
        assert_eq!(f.fclose(), 0);
        // a block sized read drops unflushed output, as glibc does
        let mut f = CFile::fopen(&n("s.bin"), "r+b").unwrap();
        assert_eq!(f.fputc(c(b'Z')), c(b'Z'));
        assert_eq!(f.fread(&mut [0; 4096]), 4096);
        assert_eq!(f.ftell(), 4096);
        assert_eq!(f.fclose(), 0);
        assert_eq!(std::fs::read(dir.join("s.bin")).unwrap()[0], b'A');

        std::fs::remove_dir_all(dir).unwrap();
    }
}
