//! Port of `sedona.web.WebReq`.  Owner: track (b).

use super::web_msg::substring_from;
use super::{out_println, web_util, InputStream, WebMsg};
use sedona::util::{array_util, Exception, Result};
use std::io::Write;
use std::ops::{Deref, DerefMut};

/// WebReq models a web request.
#[derive(Debug, Clone)]
pub struct WebReq {
    /// The headers (`extends WebMsg`).
    pub msg: WebMsg,
    /// Version string either "1.0" or "1.1".  Default is "1.0".
    pub version: String,
    /// HTTP method such as GET normalized upper-case.  Default is "GET".  `None` when a
    /// binary request carries an unknown method code (`decompressMethod` returns null).
    pub method: Option<String>,
    /// URI of the request.  Default is "/".
    pub uri: String,
    /// Message Body.
    pub body: Option<Vec<u8>>,
}

impl Default for WebReq {
    fn default() -> Self {
        WebReq::new()
    }
}

/// Read the rest of the stream (`in.read()` until -1).
pub(crate) fn read_rest(input: &mut dyn InputStream) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    loop {
        let i = input.read()?;
        if i < 0 {
            return Ok(b);
        }
        b.push(i as u8);
    }
}

/// The text body: `available()` bytes read with one `read(byte[])` (null when none).
pub(crate) fn read_text_body(input: &mut dyn InputStream) -> Result<Option<Vec<u8>>> {
    // read body - in.read() seems to block if no bytes available
    let i = input.available()?;
    if i > 0 {
        let mut body = vec![0u8; i];
        input.read_buf(&mut body)?;
        Ok(Some(body))
    } else {
        Ok(None)
    }
}

impl WebReq {
    pub fn new() -> WebReq {
        WebReq { msg: WebMsg::new(), version: "1.0".to_string(), method: Some("GET".to_string()), uri: "/".to_string(), body: None }
    }

    /// Read a request in HTTP text format (`IOException("Invalid HTTP Request:" + line)`).
    pub fn read_text(&mut self, input: &mut dyn InputStream) -> Result<()> {
        let line = WebMsg::read_line(input)?;
        // StringTokenizer(line, " "); the fields are assigned one by one, as in the original
        let mut st = line.split(' ').filter(|t| !t.is_empty());
        let invalid = || Exception::io(format!("Invalid HTTP Request:{}", line));
        self.method = Some(st.next().ok_or_else(invalid)?.to_string());
        self.uri = st.next().ok_or_else(invalid)?.to_string();
        let http = st.next().ok_or_else(invalid)?;
        self.version = substring_from(http, 5)?;
        self.msg.read_headers_text(input)?;
        if let Some(body) = read_text_body(input)? {
            self.body = Some(body);
        }
        Ok(())
    }

    /// Write a request in HTTP text format (the body, if any, is printed as hex on stdout,
    /// not written — as in the original).
    pub fn write_text(&self, out: &mut dyn Write) -> Result<()> {
        let method = self.method.as_deref().unwrap_or("null");
        WebMsg::write_line(out, &format!("{} {} HTTP/{}", method, self.uri, self.version))?;
        self.msg.write_headers_text(out)?;
        if let Some(body) = &self.body {
            out_println(&array_util::to_hex(body, 0, body.len()));
        }
        out.flush()?;
        Ok(())
    }

    /// Read a request in UDP binary format (`IOException("Bad magic:0x..")`).
    pub fn read_binary(&mut self, input: &mut dyn InputStream) -> Result<()> {
        let magic = web_util::read_u2(input)?;
        if magic != 0x6836 {
            return Err(Exception::io(format!("Bad magic:0x{:x}", magic as u32)));
        }
        let m = input.read()?;
        self.method = web_util::decompress_method(m).map(|s| s.to_string());
        self.uri = web_util::read_str(input)?;
        self.msg.read_headers_binary(input)?;
        // read body - in.read() does not seem to block here
        self.body = Some(read_rest(input)?);
        Ok(())
    }

    /// Write a request in UDP binary format.
    pub fn write_binary(&self, out: &mut dyn Write) -> Result<()> {
        web_util::write_u2(0x6836, out)?;
        // mCodesByName.get(null) is null: -1
        let code = self.method.as_deref().map(web_util::compress_method).unwrap_or(-1);
        out.write_all(&[code as u8])?;
        web_util::write_str(&self.uri, out)?;
        self.msg.write_headers_binary(out)?;
        if let Some(body) = &self.body {
            out.write_all(body)?;
        }
        out.flush()?;
        Ok(())
    }
}

impl Deref for WebReq {
    type Target = WebMsg;
    fn deref(&self) -> &WebMsg {
        &self.msg
    }
}

impl DerefMut for WebReq {
    fn deref_mut(&mut self) -> &mut WebMsg {
        &mut self.msg
    }
}
