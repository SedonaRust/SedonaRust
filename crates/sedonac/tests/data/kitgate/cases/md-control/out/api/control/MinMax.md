[![Sedona](../../logo.png)](/)
# MinMax
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > MinMax

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::MinMax
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>MinMax</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/control.png&#x22;]</code>


Min/Max object computes min and max of an input value every execute cycle
Resets min/max to input value if r == true

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

the value on which to track the min and max value
### maxOut
<code>_public_ _property_ **float maxOut** [readonly]</code>

the computed max of all in's
### minOut
<code>_public_ _property_ **float minOut** [readonly]</code>

the computed min of all in's
### r
<code>_public_ _property_ **bool r**</code>

reset input.  If r = true, then minOut and maxOut are forced to "in" value

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute computes the min/max
### reset
<code>_public_ _action_ **void reset()**</code>

reset action sets the initial values
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Start sets the initial values
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > MinMax
