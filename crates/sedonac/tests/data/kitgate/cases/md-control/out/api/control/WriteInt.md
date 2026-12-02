[![Sedona](../../logo.png)](/)
# WriteInt
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > WriteInt

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::WriteInt
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>WriteInt</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/enumPointWr.png&#x22;]</code>


WriteInt can be used to link or set a integer value.  If in is unlinked, in values can be set
by actions.

---
## Fields
<dl>
### in
<code>_public_ _property_ **int in** [summary, config]</code>

input property, persisted as config property
### out
<code>_public_ _property_ **int out** [summary, readonly]</code>

output property = in, runtime property

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### set
<code>_public_ _action_ **void set(int x)**</code>

action to in to a value
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > WriteInt
