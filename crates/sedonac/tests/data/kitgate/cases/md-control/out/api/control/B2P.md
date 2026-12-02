[![Sedona](../../logo.png)](/)
# B2P
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > B2P

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::B2P
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>B2P</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/control.png&#x22;]</code>


B2P Boolean to pulse object

out = in for one scan cycle, on rising edge of in

---
## Fields
<dl>
### in
<code>_public_ _property_ **bool in**</code>

rising edge of in causes out to go true for one cycle
### out
<code>_public_ _property_ **bool out** [readonly]</code>

out = in for one scan cycle, on rising edge of in

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Callback when component is first started in an app.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > B2P
