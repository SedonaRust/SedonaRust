[![Sedona](../../logo.png)](/)
# TickTock
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > TickTock

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::TickTock
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>TickTock</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/sine.png&#x22;]</code>


TickTock component

```
  Generates boolean square wave with ticksPerSec pulses per second
```

---
## Fields
<dl>
### out
<code>_public_ _property_ **bool out** [readonly]</code>

output pulses
### ticksPerSec
<code>_public_ _property_ **int ticksPerSec** [unit=&#x22;per_second&#x22;, min=1, max=10, config]</code>

can configure 1 to 10 pulses per second

---
## Methods
### changed
<code>_public_ _override_ **void changed([Slot](/api/sys/Slot) slot)**</code>

Behavior to execute when a property is changed externally
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Callback when component is first started in an app.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > TickTock
