[![Sedona](../../logo.png)](/)
# ISW
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ISW

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::ISW
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>ISW</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/switch.png&#x22;]</code>


ISW Integer Switch object

out = s1 ? in2 : in1

---
## Fields
<dl>
### in1
<code>_public_ _property_ **int in1**</code>

input 1
### in2
<code>_public_ _property_ **int in2**</code>

input 2
### out
<code>_public_ _property_ **int out** [readonly]</code>

out = s1 ? in2 : in1
### s1
<code>_public_ _property_ **bool s1**</code>

switch input

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ISW
