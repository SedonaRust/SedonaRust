[![Sedona](../../logo.png)](/)
# BSW
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > BSW

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::BSW
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>BSW</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/switch.png&#x22;]</code>


BSW: Boolean Switch object

if s1 is null output is null
if (s1) out = in2 else out = in1

---
## Fields
<dl>
### in1
<code>_public_ _property_ **bool in1**</code>

boolean input 1
### in2
<code>_public_ _property_ **bool in2**</code>

boolean input 2
### out
<code>_public_ _property_ **bool out** [readonly]</code>

boolean output
### s1
<code>_public_ _property_ **bool s1**</code>

if s1 is null output is null
if (s1) out = in2 else out = in1

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > BSW
