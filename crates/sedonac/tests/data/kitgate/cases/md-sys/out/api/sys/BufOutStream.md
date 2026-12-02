[![Sedona](../../logo.png)](/)
# BufOutStream
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > BufOutStream

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::OutStream](/api/sys/OutStream)
      sys::BufOutStream
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public final  class <b style='font-weight:bolder'>BufOutStream</b>  </code>

BufOutStream is used to write bytes to a memory Buf.

---
## Fields
<dl>
### buf
<code>_public_ **[Buf](/api/sys/Buf) buf**</code>

---
## Methods
### BufOutStream
<code>_public_ **void BufOutStream([Buf](/api/sys/Buf) buf)**</code>

Construct for specified Buf instance.
### write
<code>_public_ _override_ **bool write(int x)**</code>

Write a byte to the end of the buffer at buf[size].
Return true on success, false if buffer is full.
### writeBytes
<code>_public_ _override_ **bool writeBytes(byte[] b, int off, int len)**</code>

Write a block of bytes to the end of the buffer.
buffer size.  Return true on success, false if
there is not enough room in the buffer.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > BufOutStream
