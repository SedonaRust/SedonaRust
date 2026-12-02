[![Sedona](../../logo.png)](/)
# Div2
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Div2

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Div2
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Div2</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/math/divide.png&#x22;]</code>


Div2 Two Input Division object

out = in1 / in2

---
## Fields
<dl>
### div0
<code>_public_ _property_ **bool div0** [readonly]</code>

if in2 is 0, div0 is true and out gets set to 0.0
### in1
<code>_public_ _property_ **float in1**</code>

numerator value
### in2
<code>_public_ _property_ **float in2**</code>

denominator value
### out
<code>_public_ _property_ **float out** [readonly]</code>

output value

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Div2
