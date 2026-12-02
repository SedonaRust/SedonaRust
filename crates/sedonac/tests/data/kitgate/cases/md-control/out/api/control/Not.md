[![Sedona](../../logo.png)](/)
# Not
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Not

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Not
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Not</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/logic/not.png&#x22;]</code>


Not logic object

if in == null, out = null else
out = !in

---
## Fields
<dl>
### in
<code>_public_ _property_ **bool in**</code>

input
### out
<code>_public_ _property_ **bool out** [readonly]</code>

output is !input

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Not
