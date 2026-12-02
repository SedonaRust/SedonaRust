[![Sedona](../../logo.png)](/)
# RateFolder
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > RateFolder

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      [sys::Folder](/api/sys/Folder)
        sys::RateFolder
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>RateFolder</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/folder.png&#x22;]</code>


RateFolder is a folder that controls how often its children execute.
It can be used to implement an app with components that execute at
different rates.

---
## Fields
<dl>
### appCyclesToSkip
<code>_public_ _property_ **int appCyclesToSkip** [min=0, config]</code>

How many app cycles to skip between child executes.
Set to 0 to disable, i.e. children execute every cycle.

---
## Methods
### allowChildExecute
<code>_public_ _virtual_ _override_ **bool allowChildExecute()**</code>

Calculate when to allow children to execute.
### loaded
<code>_public_ _virtual_ _override_ **void loaded()**</code>

Override loaded() to init execCount.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > RateFolder
