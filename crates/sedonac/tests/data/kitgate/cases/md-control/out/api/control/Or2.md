[![Sedona](../../logo.png)](/)
# Or2
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Or2

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Or2
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Or2</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/logic/or.png&#x22;]</code>


Or2 Two input Or logic object
null inputs ignored.  If all inputs null, output is null
out = in1 || in2

---
## Fields
<dl>
### in1
<code>_public_ _property_ **bool in1**</code>

input 1
### in2
<code>_public_ _property_ **bool in2**</code>

input 2
### out
<code>_public_ _property_ **bool out** [readonly]</code>

output = in1 || in2

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Or2
