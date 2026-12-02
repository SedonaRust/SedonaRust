[![Sedona](../../logo.png)](/)
# Linearize
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Linearize

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Linearize
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Linearize</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/xy.png&#x22;]</code>


Converts a table of values into a curve using linear interpolation between
the values.  Individual slope/intercept constants are computed between the x's and y's
using the formula y = mx + b, where m = ym - yn/xm - xn

If in is not in the range of x0 to x9, then output is set to "nan"

Note that slope may be positive or negative, and is indicated by comparison
of x1 and x0 (positive if x1 > x0, negitive if x1 < x0)

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

input
### out
<code>_public_ _property_ **float out** [readonly]</code>

linearized output
### tmp
<code>_public_ **float tmp**</code>
### x0
<code>_public_ _property_ **float x0** [config]</code>

linear interpolation x0 point
### x1
<code>_public_ _property_ **float x1** [config]</code>

linear interpolation x1 point
### x2
<code>_public_ _property_ **float x2** [config]</code>

linear interpolation x2 point
### x3
<code>_public_ _property_ **float x3** [config]</code>

linear interpolation x3 point
### x4
<code>_public_ _property_ **float x4** [config]</code>

linear interpolation x4 point
### x5
<code>_public_ _property_ **float x5** [config]</code>

linear interpolation x5 point
### x6
<code>_public_ _property_ **float x6** [config]</code>

linear interpolation x6 point
### x7
<code>_public_ _property_ **float x7** [config]</code>

linear interpolation x7 point
### x8
<code>_public_ _property_ **float x8** [config]</code>

linear interpolation x8 point
### x9
<code>_public_ _property_ **float x9** [config]</code>

linear interpolation x9 point
### y0
<code>_public_ _property_ **float y0** [config]</code>

linear interpolation y0 point
### y1
<code>_public_ _property_ **float y1** [config]</code>

linear interpolation y1 point
### y2
<code>_public_ _property_ **float y2** [config]</code>

linear interpolation y2 point
### y3
<code>_public_ _property_ **float y3** [config]</code>

linear interpolation y3 point
### y4
<code>_public_ _property_ **float y4** [config]</code>

linear interpolation y4 point
### y5
<code>_public_ _property_ **float y5** [config]</code>

linear interpolation Y5 point
### y6
<code>_public_ _property_ **float y6** [config]</code>

linear interpolation Y6 point
### y7
<code>_public_ _property_ **float y7** [config]</code>

linear interpolation Y7 point
### y8
<code>_public_ _property_ **float y8** [config]</code>

linear interpolation Y8 point
### y9
<code>_public_ _property_ **float y9** [config]</code>

linear interpolation Y9 point

---
## Methods
### convert
<code>_public_ _virtual_ **void convert(float Y2, float Y1, float X2, float X1)**</code>

Convert value in to value out by using linear interpolation

```
 between point1 and point2 using formula y=mx + b
```
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan to
convert 'in'  to 'out' using linear 
interpolation between inflection points (x,y)
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Linearize
