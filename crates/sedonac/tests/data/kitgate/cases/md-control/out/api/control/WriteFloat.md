[![Sedona](../../logo.png)](/)
# WriteFloat
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > WriteFloat

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::WriteFloat
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>WriteFloat</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/numericPointWr.png&#x22;]</code>


WriteFloat can be used to link or set a float.  If in is unlinked, in values can be set
by actions.

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in** [summary, config]</code>

input property, persisted as config property
### out
<code>_public_ _property_ **float out** [summary, readonly]</code>

output property = in, runtime property

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### set
<code>_public_ _action_ **void set(float x)**</code>

action sets in to a value
### setNull
<code>_public_ _action_ **void setNull()**</code>

action sets in to null
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > WriteFloat
