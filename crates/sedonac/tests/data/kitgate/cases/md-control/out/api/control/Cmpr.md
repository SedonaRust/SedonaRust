[![Sedona](../../logo.png)](/)
# Cmpr
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Cmpr

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Cmpr
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Cmpr</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/logic/lessThan.png&#x22;]</code>


Cmpr comparison math object

xgy = x > y;
xey = x = y;
xly = x < y;

---
## Fields
<dl>
### x
<code>_public_ _property_ **float x**</code>

input x
### xey
<code>_public_ _property_ **bool xey** [readonly]</code>

xey is true if x == y
### xgy
<code>_public_ _property_ **bool xgy** [readonly]</code>

xgy is true if x > y
### xly
<code>_public_ _property_ **bool xly** [readonly]</code>

xly is true if x < y
### y
<code>_public_ _property_ **float y**</code>

input y

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Cmpr
