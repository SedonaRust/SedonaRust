[![Sedona](../../logo.png)](/)
# DlyOff
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > DlyOff

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::DlyOff
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>DlyOff</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/control.png&#x22;]</code>


DlyOff Delay Off object

```
   Delays the on to off transition by a time delay
```

---
## Fields
<dl>
### delayTime
<code>_public_ _property_ **float delayTime** [summary, unit=&#x22;second&#x22;, config]</code>

Specified hold time in sec
### hold
<code>_public_ _property_ **int hold** [unit=&#x22;millisecond&#x22;, readonly]</code>

Remaining hold time in msec
### in
<code>_public_ _property_ **bool in**</code>

Input signal
### out
<code>_public_ _property_ **bool out** [readonly]</code>

Output signal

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
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > DlyOff
