[![Sedona](../../logo.png)](/)
# ASW4
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ASW4

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::ASW4
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>ASW4</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/select.png&#x22;]</code>


Selects 1 of 4 inputs to route to output based on selector value

if (sel - startsAt) <= 0, out = in1
if (sel - startsAt) == 1, out = in2
if (sel - startsAt) == 2, out = in3
if (sel - startsAt) >= 3, out = in4

---
## Fields
<dl>
### in1
<code>_public_ _property_ **float in1**</code>

input 1
### in2
<code>_public_ _property_ **float in2**</code>

input 2
### in3
<code>_public_ _property_ **float in3**</code>

input 3
### in4
<code>_public_ _property_ **float in4**</code>

input 4
### out
<code>_public_ _property_ **float out** [readonly]</code>

output
### sel
<code>_public_ _property_ **int sel**</code>

sel, the difference of sel - startsAt is used to select the output
### startsAt
<code>_public_ _property_ **int startsAt** [config]</code>

startsAt, the difference of sel - startsAt is used to select the output

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ASW4
