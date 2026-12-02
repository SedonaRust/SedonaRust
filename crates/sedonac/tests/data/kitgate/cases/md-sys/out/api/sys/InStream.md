[![Sedona](../../logo.png)](/)
# InStream
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > InStream

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    sys::InStream
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public abstract  class <b style='font-weight:bolder'>InStream</b>  </code>

InStream is used to input text or binary data.

---
## Fields
<dl>

---
## Methods
### close
<code>_public_ _virtual_ **void close()**</code>

Close the stream.  Default implementation does nothing.
### read
<code>_public_ _abstract_ **int read()**</code>

Read an unsigned single byte. Return -1 if end
of stream is reached.
### readBool
<code>_public_ **bool readBool()**</code>

Read a boolean value of zero or non-zero.
### readBytes
<code>_public_ _abstract_ **int readBytes(byte[] b, int off, int len)**</code>

Read a block of bytes.  Return number of bytes
read into b, or -1 if end of stream.
### readChar
<code>_public_ **int readChar()**</code>

Read a single character (right now we only read ASCII).
### readF4
<code>_public_ **float readF4()**</code>

Read a four byte (32-bit) floating point value in network byte order
### readF8
<code>_public_ **double readF8()**</code>

Read a eight byte (64-bit) floating point value in network byte order
### readS4
<code>_public_ **int readS4()**</code>

Read an signed four byte (32-bit) integer in network
byte order.  Return -1 if end of stream.
### readS8
<code>_public_ **long readS8()**</code>

Read an signed eight byte (64-bit) integer in network
byte order.  Return -1 if end of stream.
### readStr
<code>_public_ **bool readStr([Str](/api/sys/Str) s, int max)**</code>

Read a null terminated string into a buffer.
Return true on success, false on error or end
of stream.
### readU2
<code>_public_ **int readU2()**</code>

Read an unsigned two byte integer in network
byte order.  Return -1 if end of stream.
### skip
<code>_public_ **void skip(int n)**</code>

Skip n number of bytes.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > InStream
