[![Sedona](../../logo.png)](/)
# Timer
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Timer

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Timer
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Timer</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/clock.png&#x22;]</code>


Timer outputs a pulse for the configured amount of time
"in" is used to fire the timer:

```
   - if low, out is forced to false
   - if high, out = 1 until timer reaches "time" seconds
 Alternatively, the pulse can be fired from the "Start Timer" action if run is not linked.
```

---
## Fields
<dl>
### left
<code>_public_ _property_ **int left** [summary, unit=&#x22;second&#x22;, readonly]</code>

Time left on the timer if running, in seconds
If not running, this value is 0
### out
<code>_public_ _property_ **bool out** [readonly]</code>

The timed output pulse
### run
<code>_public_ _property_ **bool run** [falseText=&#x22;stop&#x22;, trueText=&#x22;run&#x22;]</code>

Used to fire the timer on transition from false -> true
### time
<code>_public_ _property_ **int time** [summary, unit=&#x22;second&#x22;, config]</code>

Desired duration of the output pulse, in seconds

---
## Methods
### changed
<code>_public_ _virtual_ _override_ **void changed([Slot](/api/sys/Slot) slot)**</code>

override changed to recompute ms length of the timer if the time changes
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### resetTimer
<code>_public_ _action_ **void resetTimer()**</code>

Action to reset the timer.  Any time already in progress is immediately canceled,
and the "left" is set to 0 sec
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

start computes the ms length of the timer
### startTimer
<code>_public_ _action_ **void startTimer()**</code>

Used to manually start the timer in cases where there is no link to "in" property
Issuing this command while the timer is already active will reset/restart the timer
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Timer
