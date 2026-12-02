[![Sedona](../../logo.png)](/)
# Str
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Str

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::Str
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public final  class <b style='font-weight:bolder'>Str</b>  </code>

Str encapsulates a byte array which stores a string of ASCII
characters terminated by the null character.  The characters must
be less then 128 (the high bit must clear) for future UTF-8
support.

---
## Fields
<dl>

---
## Methods
### Str
<code>_public_ **void Str(int bufLen)**</code>

The inline constructor for Str requires the max size
of the character buffer including the space for the null
terminator.  For the following declaration declares a Str
with enough memory to store 3 ASCII characters:

```
  inline Str(4) mystr
```
### copyFromStr
<code>_public_ **bool copyFromStr([Str](/api/sys/Str) from, int max)**</code>

Copy the specified string into this string's memory
buffer.  If the specified string contains more than max
characters including the null terminator then return false
and truncate the copy.  Max should always be the size
of this string's buffer.
### equals
<code>_public_ **bool equals([Str](/api/sys/Str) that)**</code>

Return if two strings contain the exact same characters.
### equalsRegion
<code>_public_ **bool equalsRegion([Str](/api/sys/Str) that, int start, int end)**</code>

Return if this entire string equals a region within 
the specified string.  Start index is inclusive and 
end index is exclusive.  The start index must be a valid index 
into the specified string's memory space, but the end 
index can be larger than the memory size.
### fromBytes
<code>_public_ _static_ _native_ **[Str](/api/sys/Str) fromBytes(byte[] buf, int off)**</code>

Return a Str reference into the byte array at the specified
offset.  In the SVM we return a pointer to buf+off.  In the JVM
we return a new StrRef with the specified offset.  No guarantee 
is made that the buffer contains the null terminator.
### get
<code>_public_ **int get(int index)**</code>

Get the character at the specified index.
### index
<code>_public_ **int index(int ch)**</code>

Return if the index of the specified character 
or -1 if not found in this string.
### length
<code>_public_ **int length()**</code>

Return number of characters in the string not including
the null terminating character.
### parseInt
<code>_public_ **int parseInt()**</code>

Parse this string into an integer or return -1.
### set
<code>_public_ **void set(int index, int ch)**</code>

Set the character at the specified index.
### startsWith
<code>_public_ **bool startsWith([Str](/api/sys/Str) that)**</code>

Return if this string starts with the specified string.
### suffix
<code>_public_ **[Str](/api/sys/Str) suffix(int newStart)**</code>

Perform an in-place trim on the string pointer by
removing leading characters up to index 'newStart'.
Note this method will return a different reference,
the starting position of the new string, but the
underlying memory does not change.
### toBytes
<code>_public_ **byte[] toBytes()**</code>

Get the backing byte array of this String.
### trim
<code>_public_ **[Str](/api/sys/Str) trim()**</code>

Perform an in-place trim on the string pointer by
removing any leading or trailing space characters.
Note this method will change the characters in the
string's buffer and will return a different reference
the starting position of the new string.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Str
