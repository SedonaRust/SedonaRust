[![Sedona](../../logo.png)](/)
# Buf
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Buf

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::Buf
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public final  class <b style='font-weight:bolder'>Buf</b>  </code>

Buf encapsulates a fixed capacity byte[].  The fixed
capacity is available via the 'bytesLen' field.  At any
time a variable number of bytes are actually used as
defined by the 'size' field.  Use the BufInStream and
BufOutStream classes to perform memory based IO against
a Buf instance.

---
## Fields
<dl>
### bytes
<code>_public_ _inline_ **byte[] bytes**</code>
### bytesLen
<code>_public_ **short bytesLen**</code>
### size
<code>_public_ **short size**</code>

---
## Methods
### Buf
<code>_public_ **void Buf(int maxBufLen)**</code>

Construct a buffer with the specified maximum size.
### clear
<code>_public_ **void clear()**</code>

Set size to zero.  The data remains untouched, but the
buffer is ready to be used to begin writing from scratch.
### copyFromBuf
<code>_public_ **void copyFromBuf([Buf](/api/sys/Buf) that)**</code>

Copy the specified buffer bytes into this buffer's bytes and 
update size.  If the specified buffer contains more than 
bytesLen bytes then the copy is truncated.
### copyFromBytes
<code>_public_ **void copyFromBytes(byte[] that, int off, int len)**</code>

Copy the specified byte array into this buffer's bytes and 
update size.  If the specified length is greater than 
bytesLen bytes then the copy is truncated.
### copyFromStr
<code>_public_ **bool copyFromStr([Str](/api/sys/Str) s)**</code>

Copy the specified string including its null terminator
into this buffer bytes field and update size accordingly.
If the specified string contains more than bytesLen characters
including the null terminator then return false and truncate
the copy.  If truncated we still add a null terminator.
### get
<code>_public_ **int get(int index)**</code>

Get the byte at the specified index.
### toStr
<code>_public_ **[Str](/api/sys/Str) toStr()** [javaNative]</code>

Return the bytes cast to a Str reference.  No guarantee
is made whether the string is actually null terminated.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Buf
