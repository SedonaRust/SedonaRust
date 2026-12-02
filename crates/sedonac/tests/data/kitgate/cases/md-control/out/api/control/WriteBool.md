[![Sedona](../../logo.png)](/)
# WriteBool
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > WriteBool

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::WriteBool
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>WriteBool</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/booleanPointWr.png&#x22;]</code>


WriteBool can be used to link or set a boolean.  If in is unlinked, in values can be set
by actions.

---
## Fields
<dl>
### in
<code>_public_ _property_ **bool in** [summary, config]</code>

input property, persisted as config property
### out
<code>_public_ _property_ **bool out** [summary, readonly]</code>

output property = in, runtime property

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### setFalse
<code>_public_ _action_ **void setFalse()**</code>

action to set in to false
### setNull
<code>_public_ _action_ **void setNull()**</code>

action to set out to null
### setTrue
<code>_public_ _action_ **void setTrue()**</code>

action to set in to true
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > WriteBool
