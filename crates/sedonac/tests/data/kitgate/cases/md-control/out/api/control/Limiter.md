[![Sedona](../../logo.png)](/)
# Limiter
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Limiter

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Limiter
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Limiter</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/limit.png&#x22;]</code>


Limits input between two configured values
If (in < lowLmt), out = lowLmt
else if (in > highLmt), out = highLmt
else out = in

---
## Fields
<dl>
### highLmt
<code>_public_ _property_ **float highLmt** [config]</code>

high limit value. If (in > highLmt), out = highLmt
### in
<code>_public_ _property_ **float in**</code>

input value
### lowLmt
<code>_public_ _property_ **float lowLmt** [config]</code>

low limit value. If (in < lowLmt), out = lowLmt
### out
<code>_public_ _property_ **float out** [readonly]</code>

the range limited output

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Limiter
