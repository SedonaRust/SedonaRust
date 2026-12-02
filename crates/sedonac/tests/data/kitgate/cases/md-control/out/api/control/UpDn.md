[![Sedona](../../logo.png)](/)
# UpDn
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > UpDn

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::UpDn
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>UpDn</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/control.png&#x22;]</code>


UpDn Up/down counter object

---
## Fields
<dl>
### cDwn
<code>_public_ _property_ **bool cDwn** [summary, config]</code>

Count down if true; o/w count up
### holdAtLimit
<code>_public_ _property_ **bool holdAtLimit** [config]</code>

Stop counting when limit reached if true
### in
<code>_public_ _property_ **bool in**</code>

Increment/decrement counter on positive edge
### limit
<code>_public_ _property_ **float limit** [config]</code>

Overflow limit
### out
<code>_public_ _property_ **float out** [readonly]</code>

Current count
### ovr
<code>_public_ _property_ **bool ovr** [readonly]</code>

Overflow indicator
### rst
<code>_public_ _property_ **bool rst**</code>

Reset count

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
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > UpDn
