[![Sedona](../../logo.png)](/)
# BufInStream
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > BufInStream

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::InStream](/api/sys/InStream)
      sys::BufInStream
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public final  class <b style='font-weight:bolder'>BufInStream</b>  </code>

BufInStream is used to read bytes from a memory Buf.

---
## Fields
<dl>
### buf
<code>_public_ **[Buf](/api/sys/Buf) buf**</code>
### pos
<code>_public_ **short pos**</code>

---
## Methods
### BufInStream
<code>_public_ **void BufInStream([Buf](/api/sys/Buf) buf)**</code>

Construct for specified Buf instance.
### read
<code>_public_ _override_ **int read()**</code>

Read the next byte at pos and increment pos.
Return -1 if pos >= size.
### readBytes
<code>_public_ _override_ **int readBytes(byte[] b, int off, int len)**</code>

Read the next block of available bytes starting from pos.
Return the number of bytes copied into b and advance
the position likewise.
### readStrInPlace
<code>_public_ **[Str](/api/sys/Str) readStrInPlace([Str](/api/sys/Str) str)**</code>

Read the current position as a null terminated
string.  Return null on error.
### rewind
<code>_public_ **void rewind()**</code>

Rewind sets the pos back to zero to begin
reading the Buf from the beginning.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > BufInStream
