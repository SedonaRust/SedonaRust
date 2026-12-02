[![Sedona](../../logo.png)](/)
# Neg
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Neg

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Neg
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Neg</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/math/subtract.png&#x22;]</code>


Neg Negate math object

out = -in

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

input
### out
<code>_public_ _property_ **float out** [readonly]</code>

output is negative of the input

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Neg
