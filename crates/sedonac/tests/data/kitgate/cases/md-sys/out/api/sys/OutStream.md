[![Sedona](../../logo.png)](/)
# OutStream
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > OutStream

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    sys::OutStream
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public abstract  class <b style='font-weight:bolder'>OutStream</b>  </code>

OutStream is used to output printed text or binary encoded data.

---
## Fields
<dl>

---
## Methods
### close
<code>_public_ _virtual_ **void close()**</code>

Close the stream.  Default implementation does nothing.
### flush
<code>_public_ _virtual_ **void flush()**</code>

Flush the stream.  Default implementation does nothing.
### fsync
<code>_public_ _virtual_ **void fsync()**</code>

Synchronize file's state with storage device.  Default implementation does nothing.
### nl
<code>_public_ **[OutStream](/api/sys/OutStream) nl()**</code>

Print a newline character.  Return this.
### print
<code>_public_ **[OutStream](/api/sys/OutStream) print([Str](/api/sys/Str) s)**</code>

Print the specified string.  Return this.
### printBool
<code>_public_ **[OutStream](/api/sys/OutStream) printBool(bool x)**</code>

Print a string for the specified boolean.  Return this.
### printChar
<code>_public_ **[OutStream](/api/sys/OutStream) printChar(int x)**</code>

Print the integer as a character.  Return this.
### printDouble
<code>_public_ **[OutStream](/api/sys/OutStream) printDouble(double x)**</code>

Print the double as a string.
### printFloat
<code>_public_ **[OutStream](/api/sys/OutStream) printFloat(float x)**</code>

Print the float as a string.
### printHex
<code>_public_ **[OutStream](/api/sys/OutStream) printHex(int x)**</code>

Print the integer as an unsigned hexadecimal string.
### printInt
<code>_public_ **[OutStream](/api/sys/OutStream) printInt(int x)**</code>

Print the integer as a signed decimal string.  Return this.
### printLong
<code>_public_ **[OutStream](/api/sys/OutStream) printLong(long x)**</code>

Print the long as a signed decimal string.  Return this.
### printLongHex
<code>_public_ **[OutStream](/api/sys/OutStream) printLongHex(long x)**</code>

Print the long as an unsigned hexadecimal string.
### printPad
<code>_public_ **[OutStream](/api/sys/OutStream) printPad([Str](/api/sys/Str) s, int width)**</code>

Print the specified string left justified according
the specified padding width.  Return this.
### write
<code>_public_ _abstract_ **bool write(int b)**</code>

Write a single byte.
Return true on success, false on failure.
### writeBool
<code>_public_ **bool writeBool(bool b)**</code>

Write a bool 1 or 0.
Return true on success or fail on failure.
### writeBytes
<code>_public_ _abstract_ **bool writeBytes(byte[] b, int off, int len)**</code>

Write a block of bytes.
Return true on success, false on failure.
### writeChar
<code>_public_ **bool writeChar(int b)**</code>

Write a character.
Return true on success or fail on failure.
### writeF4
<code>_public_ **bool writeF4(float v)**</code>

Write a four byte (32-bit) floating point value in network 
byte order.  Return true on success, false on failure.
### writeF8
<code>_public_ **bool writeF8(double v)**</code>

Write an eight byte (64-bit) floating point value in network 
byte order.  Return true on success, false on failure.
### writeI2
<code>_public_ **bool writeI2(int v)**</code>

Write a two byte integer in network byte order.
Return true on success, false on failure.
### writeI4
<code>_public_ **bool writeI4(int v)**</code>

Write a four byte (32-bit) integer in network byte order.
Return true on success, false on failure.
### writeI8
<code>_public_ **bool writeI8(long v)**</code>

Write a eight byte (64-bit) integer in network byte order.
Return true on success, false on failure.
### writeStr
<code>_public_ **bool writeStr([Str](/api/sys/Str) s)**</code>

Write the null terminated string.
Return true on success, false on failure.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > OutStream
