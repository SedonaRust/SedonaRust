[![Sedona](../../logo.png)](/)
# SRLatch
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > SRLatch

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::SRLatch
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>SRLatch</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/control.png&#x22;]</code>


SRLatch Set Reset Latch object

if ^s out = true;
if ^r out = false;
If both inputs have rising edges, out becomes false

---
## Fields
<dl>
### lastReset
<code>_public_ **bool lastReset**</code>
### lastSet
<code>_public_ **bool lastSet**</code>
### out
<code>_public_ _property_ **bool out** [readonly]</code>

output
### r
<code>_public_ _property_ **bool r**</code>

On rising edge of r, out becomes false
### s
<code>_public_ _property_ **bool s**</code>

On rising edge of s, out becomes true

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.

On rising edge of s, out becomes true
On rising edge of r, out becomes false
If both inputs have rising edges, out becomes false
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Callback when component is first started in an app.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > SRLatch
