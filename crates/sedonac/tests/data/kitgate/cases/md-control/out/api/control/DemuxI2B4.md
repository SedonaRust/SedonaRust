[![Sedona](../../logo.png)](/)
# DemuxI2B4
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > DemuxI2B4

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::DemuxI2B4
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>DemuxI2B4</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/switch.png&#x22;]</code>


Demuxes an integer count input into 4 boolean outputs.
By setting "startsAt" appropriately, N objects
can demux to N*4 outputs (ie, you can create a 4x, 8x, 16x, etc demux)
if in == startsAt + 0, out1 is true, else false
if in == startsAt + 1, out2 is true, else false
if in == startsAt + 2, out3 is true, else false
if in == startsAt + 3, out4 is true, else false

---
## Fields
<dl>
### in
<code>_public_ _property_ **int in**</code>

input
### out1
<code>_public_ _property_ **bool out1** [readonly]</code>

if in == startsAt + 0, out1 is true, else false
### out2
<code>_public_ _property_ **bool out2** [readonly]</code>

if in == startsAt + 1, out2 is true, else false
### out3
<code>_public_ _property_ **bool out3** [readonly]</code>

if in == startsAt + 2, out3 is true, else false
### out4
<code>_public_ _property_ **bool out4** [readonly]</code>

if in == startsAt + 3, out4 is true, else false
### startsAt
<code>_public_ _property_ **int startsAt** [config]</code>

starting value for in

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > DemuxI2B4
