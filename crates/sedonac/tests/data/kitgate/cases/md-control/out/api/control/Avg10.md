[![Sedona](../../logo.png)](/)
# Avg10
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Avg10

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Avg10
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Avg10</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/math/average.png&#x22;]</code>


Avg Running Average math object

```
  out = (sum last 10 value)/10
```

```
  Samples current value again if value has not changed in maxTime msec.
  For first ten samples, averages only the samples recd.
```

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

input value to be averaged
### maxTime
<code>_public_ _property_ **int maxTime** [unit=&#x22;millisecond&#x22;, config]</code>

if maxTime == 0, then average every scan
if maxTime > 0, then average a new sample every maxTime milliseconds

```
                or every scan, whichever is greater.
```
### out
<code>_public_ _property_ **float out** [readonly]</code>

averaged output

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

Callback when component is first started in an app,
before the first call to propagateLinksTo() or execute().
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Avg10
