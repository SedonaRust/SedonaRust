//! Port of `sedona.web.WebRes`.  Owner: track (b).

use super::web_msg::{index_of, substring, substring_from};
use super::web_req::{read_rest, read_text_body};
use super::{out_println, web_util, InputStream, WebMsg};
use sedona::util::{array_util, java, Exception, Result};
use std::io::Write;
use std::ops::{Deref, DerefMut};

/// WebRes models a web response.
#[derive(Debug, Clone)]
pub struct WebRes {
    /// The headers (`extends WebMsg`).
    pub msg: WebMsg,
    /// Version of response - either "1.0" or "1.1".  Default is "1.0".
    pub version: String,
    /// HTTP status code for response.  Default is 200.
    pub code: i32,
    /// HTTP reason phrase which should match response code.  Default is "-".
    pub reason: String,
    /// Message Body.
    pub body: Option<Vec<u8>>,
}

impl Default for WebRes {
    fn default() -> Self {
        WebRes::new()
    }
}

impl WebRes {
    pub fn new() -> WebRes {
        WebRes { msg: WebMsg::new(), version: "1.0".to_string(), code: 200, reason: "-".to_string(), body: None }
    }

    /// Read a response in HTTP text format.  Note the original's inverted check, kept: a
    /// status line that *does* start with `HTTP/1.0 ` or `HTTP/1.1` is rejected with
    /// `IOException("Invalid HTTP response: " + line)`.
    pub fn read_text(&mut self, input: &mut dyn InputStream) -> Result<()> {
        let line = WebMsg::read_line(input)?;
        if line.starts_with("HTTP/1.0 ") || line.starts_with("HTTP/1.1") {
            return Err(Exception::io(format!("Invalid HTTP response: {}", line)));
        }
        self.version = substring(&line, 5, 8)?;
        let rest = substring_from(&line, 8)?;
        let line = java::trim(&rest);
        let sp = index_of(line, ' ');
        self.code = java::parse_int(&substring(line, 0, sp)?)?;
        self.reason = java::trim(&substring_from(line, sp + 1)?).to_string();
        self.msg.read_headers_text(input)?;
        if let Some(body) = read_text_body(input)? {
            self.body = Some(body);
        }
        Ok(())
    }

    /// Write a response in HTTP text format (body printed as hex on stdout, not written).
    pub fn write_text(&self, out: &mut dyn Write) -> Result<()> {
        WebMsg::write_line(out, &format!("HTTP/{} {} {}", self.version, self.code, self.reason))?;
        self.msg.write_headers_text(out)?;
        if let Some(body) = &self.body {
            out_println(&array_util::to_hex(body, 0, body.len()));
        }
        out.flush()?;
        Ok(())
    }

    /// Read a response in UDP binary format.
    pub fn read_binary(&mut self, input: &mut dyn InputStream) -> Result<()> {
        web_util::read_u2(input)?; // magic
        self.code = web_util::decompress_status_code(input.read()?);
        self.reason = web_util::http_code_to_reason(self.code).to_string();
        self.msg.read_headers_binary(input)?;
        // read body - in.read() does not seem to block here
        self.body = Some(read_rest(input)?);
        Ok(())
    }

    /// Write a response in UDP binary format.
    pub fn write_binary(&self, out: &mut dyn Write) -> Result<()> {
        web_util::write_u2(0x4836, out)?;
        out.write_all(&[web_util::compress_status_code(self.code) as u8])?;
        self.msg.write_headers_binary(out)?;
        if let Some(body) = &self.body {
            out.write_all(body)?;
        }
        out.flush()?;
        Ok(())
    }
}

impl Deref for WebRes {
    type Target = WebMsg;
    fn deref(&self) -> &WebMsg {
        &self.msg
    }
}

impl DerefMut for WebRes {
    fn deref_mut(&mut self) -> &mut WebMsg {
        &mut self.msg
    }
}
