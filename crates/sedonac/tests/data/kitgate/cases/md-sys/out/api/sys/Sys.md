[![Sedona](../../logo.png)](/)
# Sys
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys)

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::Sys
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Sys</b>  </code>

Sys provides access to the system environment.

---
## Fields
<dl>
### app
<code>_public_ _static_ _inline_ **[App](/api/sys/App) app**</code>

The application instance for the VM
### bootTime
<code>_public_ _static_ **long bootTime**</code>

The time in nanosecond ticks the Sedona runtime was booted
### kits
<code>_public_ _static_ _const_ **[Kit](/api/sys/Kit)[] kits**</code>

The list of kits installed in this environment.
### kitsLen
<code>_public_ _static_ _const_ _define_ **int kitsLen**</code>

The number of items in the kits array.
### logLevels
<code>_public_ _static_ _inline_ **byte[] logLevels**</code>

The current severity level of each log
### logs
<code>_public_ _static_ _const_ **[Log](/api/sys/Log)[] logs**</code>

The list of logs installed in this environment.
### logsLen
<code>_public_ _static_ _const_ _define_ **int logsLen**</code>

The number of items in the logs array.
### maxInt
<code>_public_ _static_ _const_ _define_ **int maxInt**</code>

Max value of a 32-bit signed integer: 2,147,483,647
### maxLong
<code>_public_ _static_ _const_ _define_ **long maxLong**</code>

Max value of a 64-bit signed integer: 9,223,372,036,854,775,807
### minInt
<code>_public_ _static_ _const_ _define_ **int minInt**</code>

Min value of a 32-bit signed integer: -2,147,483,648
### minLong
<code>_public_ _static_ _const_ _define_ **long minLong**</code>

Min value of a 64-bit signed integer: -9,223,372,036,854,775,808
### nullIn
<code>_public_ _static_ _inline_ **[InStream](/api/sys/InStream) nullIn**</code>

The null input stream is always at end of file.
### nullOut
<code>_public_ _static_ _inline_ **[OutStream](/api/sys/OutStream) nullOut**</code>

The null output stream sinks its output to nowhere.
### out
<code>_public_ _static_ _inline_ **[OutStream](/api/sys/OutStream) out**</code>

Standard output stream.
### sizeofRef
<code>_public_ _static_ _const_ _define_ **int sizeofRef**</code>

Size in bytes of a reference/pointer on this system.

---
## Methods
### andBytes
<code>_public_ _static_ _native_ **void andBytes(int mask, byte[] bytes, int off, int len)**</code>

Perform a bitwise "and" using the specified mask on each
byte in the bytes array.
### bitsToDouble
<code>_public_ _static_ _native_ **double bitsToDouble(long bits)**</code>

Return a 64-bit floating point value according to the
IEEE 754 floating-point "double format" bit layout.
### bitsToFloat
<code>_public_ _static_ _native_ **float bitsToFloat(int bits)**</code>

Return a 32-bit floating point value according to the
IEEE 754 floating-point "single format" bit layout.
### compareBytes
<code>_public_ _static_ _native_ **int compareBytes(byte[] a, int aOff, byte[] b, int bOff, int len)**</code>

Compare two byte arrays for equality. If equal return 0, if
a is less than b return -1, if a greater than b return 1.
### copy
<code>_public_ _static_ _native_ **void copy(byte[] src, int srcOff, byte[] dest, int destOff, int num)**</code>

Copy num bytes from the source byte array to the destination byte
array.  The arrays may be overlapping (like memmove, not memcpy).
### doubleStr
<code>_public_ _static_ _native_ **[Str](/api/sys/Str) doubleStr(double v)**</code>

Format a double into a string.
The string is stored in a static shared buffer.
### doubleToBits
<code>_public_ _static_ _native_ **long doubleToBits(double v)**</code>

Return a long representation of a 64-bit floating point
value according to the IEEE 754 floating-point "double format"
bit layout.
### findKit
<code>_public_ _static_ **[Kit](/api/sys/Kit) findKit([Str](/api/sys/Str) name)**</code>

Find a kit by its unique name or return null if not found.
### findLog
<code>_public_ _static_ **[Log](/api/sys/Log) findLog([Str](/api/sys/Str) qname)**</code>

Find a log by its qualified name or return null if not found.
### findType
<code>_public_ _static_ **[Type](/api/sys/Type) findType([Str](/api/sys/Str) qname)**</code>

Find a type by its qualified name such as 
"sys::Component" or return null if not found.
### floatStr
<code>_public_ _static_ _native_ **[Str](/api/sys/Str) floatStr(float v)**</code>

Format a float into a string.
The string is stored in a static shared buffer.
### floatToBits
<code>_public_ _static_ _native_ **int floatToBits(float v)**</code>

Return an integer representation of a 32-bit floating point
value according to the IEEE 754 floating-point "single format"
bit layout.
### fromDigit
<code>_public_ _static_ **int fromDigit(int digit)**</code>

Return the numeric value of a decimal character:

```
  '0' -> 0
  '9' -> 9
```

Return -1 if not a valid decimal digit.
### fromHexDigit
<code>_public_ _static_ **int fromHexDigit(int digit)**</code>

Return the numeric value of an decimal character:

```
  '0' -> 0
  '9' -> 9
  'a' or 'A' -> 10
  'f' or 'F' -> 15
```

Return -1 if not a valid hex digit.
### hexStr
<code>_public_ _static_ _native_ **[Str](/api/sys/Str) hexStr(int v)**</code>

Format an integer as a hexadecimal string.
The string is stored in a static shared buffer.
### intStr
<code>_public_ _static_ _native_ **[Str](/api/sys/Str) intStr(int v)**</code>

Format an integer as a decimal string.
The string is stored in a static shared buffer.
### kit
<code>_public_ _static_ **[Kit](/api/sys/Kit) kit(int id)**</code>

Get the kit for the specified id or return null if out of range.
### log
<code>_public_ _static_ **[Log](/api/sys/Log) log(int id)**</code>

Get the log for the specified id or return null if out of range.
### longHexStr
<code>_public_ _static_ _native_ **[Str](/api/sys/Str) longHexStr(long v)**</code>

Format the 64-bit integer into a hexidecimal string.
The string is stored in a static shared buffer.
### longStr
<code>_public_ _static_ _native_ **[Str](/api/sys/Str) longStr(long v)**</code>

Format the 64-bit integer into a string.
The string is stored in a static shared buffer.
### main
<code>_public_ _static_ **int main([Str](/api/sys/Str)[] args, int argsLen)**</code>

Standard main entry point.
### max
<code>_public_ _static_ **int max(int a, int b)**</code>

Return the max of two ints.
### min
<code>_public_ _static_ **int min(int a, int b)**</code>

Return the min of two ints.
### orBytes
<code>_public_ _static_ _native_ **void orBytes(int mask, byte[] bytes, int off, int len)**</code>

Perform a bitwise "or" using the specified mask on each
byte in the bytes array.
### printVer
<code>_public_ _static_ **void printVer([OutStream](/api/sys/OutStream) out)**</code>

Print version information to the output stream.
### rand
<code>_public_ _static_ _native_ **int rand()**</code>

Generate a random 32-bit integer.
### resume
<code>_public_ _static_ **int resume([Str](/api/sys/Str)[] args, int argsLen)**</code>

This is the entry point where native code resumes the 
Sedona VM from a yield or hibernate state.  VM heap
remains intact.
### scodeAddr
<code>_public_ _static_ _native_ **byte[] scodeAddr()**</code>

Get the base address of the scode image as a byte pointer.
INTERNAL USE ONLY.
### setBytes
<code>_public_ _static_ _native_ **void setBytes(int val, byte[] bytes, int off, int len)**</code>

Set all the bytes in the specified array to val.
### shutdown
<code>_public_ _static_ **int shutdown(int result)**</code>

This method unwinds the Sedona call stack and the VM exits
with the given error code.

If it returns 'Err.hibernate' or 'Err.yield', the Sedona heap 
remains intact and can be restarted via 'resume' entry point

If the specified result is not the hibernate or yield error
codes, then stop the application and cleanup memory.
### sleep
<code>_public_ _static_ _native_ **void sleep(long t)**</code>

Sleep for the specified time in nanosecond ticks.
If t <= 0, then sleep should return immediately.

This method is for use by App and test code only.  Do not call from
within Component execute() or Service work() methods.
### ticks
<code>_public_ _static_ _native_ **long ticks()**</code>

Get the current time as a 64-bit integer of nanosecond ticks.  
Ticks are not necessarily based on wall-time, but rather based 
on an arbitrary epoch (typically the boot time of the host)
### type
<code>_public_ _static_ **[Type](/api/sys/Type) type(int kitId, int typeId)**</code>

Get the type for the specified kit and type id or
return null if out of range.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys)
