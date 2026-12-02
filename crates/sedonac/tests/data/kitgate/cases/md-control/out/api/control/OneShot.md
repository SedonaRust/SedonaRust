[![Sedona](../../logo.png)](/)
# OneShot
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > OneShot

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::OneShot
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>OneShot</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/control.png&#x22;]</code>


OneShot:  Boolean one-shot pulse generator

```
   out = true for pulseWidth sec, beginning at rising edge of in
   pulse retriggers on each rising edge of in, if canRetrig = true
```

---
## Fields
<dl>
### canRetrig
<code>_public_ _property_ **bool canRetrig** [config]</code>

If true, subsequent edges on input will restart pulse width measurement

```
   (resulting in wider overall output pulse)
```
### in
<code>_public_ _property_ **bool in**</code>

Input signal
### out
<code>_public_ _property_ **bool out** [readonly]</code>

Output signal
### pulseWidth
<code>_public_ _property_ **float pulseWidth** [unit=&#x22;second&#x22;, min=0, config]</code>

Width of desired output pulse, in seconds

---
## Methods
### clear
<code>_public_ _action_ **void clear()**</code>

Clears the output immediately, cancelling any pulse in progress
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Callback when component is first started in an app.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > OneShot
