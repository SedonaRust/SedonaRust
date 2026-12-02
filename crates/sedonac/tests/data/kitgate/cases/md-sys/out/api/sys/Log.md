[![Sedona](../../logo.png)](/)
# Log
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Log

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::Log
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public const  class <b style='font-weight:bolder'>Log</b>  </code>

Log is used to embed error, warning, message, and
trace logging into Sedona software.

---
## Fields
<dl>
### ERROR
<code>_public_ _static_ _const_ _define_ **int ERROR**</code>

Logging is enabled only for errors
### MESSAGE
<code>_public_ _static_ _const_ _define_ **int MESSAGE**</code>

Logging is enabled for errors, warning, and messages
### NONE
<code>_public_ _static_ _const_ _define_ **int NONE**</code>

Logging is disabled
### TRACE
<code>_public_ _static_ _const_ _define_ **int TRACE**</code>

Logging is enabled for all levels
### WARNING
<code>_public_ _static_ _const_ _define_ **int WARNING**</code>

Logging is enabled for errors and warning
### id
<code>_public_ _const_ **short id**</code>

Index of this log in the Sys.logs array.
### qname
<code>_public_ _const_ **[Str](/api/sys/Str) qname**</code>

Unique qualified name of this log in the VM.

---
## Methods
### error
<code>_public_ **[OutStream](/api/sys/OutStream) error([Str](/api/sys/Str) msg)**</code>

Log an error record.
### isError
<code>_public_ **bool isError()**</code>

Is current level error or greater.
### isMessage
<code>_public_ **bool isMessage()**</code>

Is current level message or greater.
### isTrace
<code>_public_ **bool isTrace()**</code>

Is current level trace or greater.
### isWarning
<code>_public_ **bool isWarning()**</code>

Is current level warning or greater.
### level
<code>_public_ **int level()**</code>

Get the currently configured severity level
enabled for this Log.  The level is NONE, ERROR,
WARNING, MESSAGE, and TRACE.
### levelStr
<code>_public_ _static_ **[Str](/api/sys/Str) levelStr(int logLevel)**</code>

Return the currently configured severity level
enabled for this Log.  The level is NONE, ERROR,
WARNING, MESSAGE, and TRACE.
### message
<code>_public_ **[OutStream](/api/sys/OutStream) message([Str](/api/sys/Str) msg)**</code>

Log a message record.
### setLevel
<code>_public_ **void setLevel(int newLevel)**</code>

Set the severity level for this Log.  
Possible levels are NONE, ERROR, WARNING, MESSAGE, 
and TRACE.  (no error checking on arg)
### trace
<code>_public_ **[OutStream](/api/sys/OutStream) trace([Str](/api/sys/Str) msg)**</code>

Log a trace record.
### warning
<code>_public_ **[OutStream](/api/sys/OutStream) warning([Str](/api/sys/Str) msg)**</code>

Log a warning record.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Log
