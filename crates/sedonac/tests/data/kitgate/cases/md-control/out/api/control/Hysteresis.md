[![Sedona](../../logo.png)](/)
# Hysteresis
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Hysteresis

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Hysteresis
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Hysteresis</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/hysteresis.png&#x22;]</code>


Applies hysteresis to an input value to set a boolean out.

NOTE: If "Rising Edge" > "Falling Edge", then out behaves "normally", ie

```
  out switches to "true" when in rises above "Rising Edge", and switches back
  to "false" when in falls below "Falling Edge"
                  Falling    Rising
                   Edge       Edge
                     |----------|-------
                     |          |
             --------|----------|
```

NOTE: If "Rising Edge" < "Falling Edge", then out behaves "inverted", ie

```
  out switches to "false" when in rises above "Falling Edge", and switches back
  to "true" when in falls below "Rising Edge"
                  Rising     Falling
                   Edge        Edge
             --------|----------|
                     |          |
                     |----------|-------
```

NOTE: If "Rising Edge" == "Falling Edge", this object become a simple

```
 comparator, where if in > Rising Edge, then out = true
```

---
## Fields
<dl>
### fallingEdge
<code>_public_ _property_ **float fallingEdge** [defaultOnClone, config]</code>

threshold for falling edge
### in
<code>_public_ _property_ **float in**</code>

input value to which hysteresis is to be applied
### out
<code>_public_ _property_ **bool out** [readonly]</code>

boolean output
### risingEdge
<code>_public_ _property_ **float risingEdge** [defaultOnClone, config]</code>

threshold for rising edge

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Hysteresis
