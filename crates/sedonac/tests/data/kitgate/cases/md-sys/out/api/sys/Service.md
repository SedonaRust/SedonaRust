[![Sedona](../../logo.png)](/)
# Service
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Service

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      sys::Service
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public abstract  class <b style='font-weight:bolder'>Service</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/gears.png&#x22;]</code>


Service is a component which gets to execute background
work between execution cycles.  Services are also designed
to be looked up by type within an application.

---
## Fields
<dl>
### nextService
<code>_public_ **[Service](/api/sys/Service) nextService**</code>

Used for App's linked list of services

---
## Methods
### canHibernate
<code>_public_ _virtual_ **bool canHibernate()**</code>

Return true if this Service will allow hibernation.
Default is to return true, subclass must override
if it has a need to prevent hibernation.
### onHibernate
<code>_public_ _virtual_ **void onHibernate()**</code>

Callback when device is entering low-power sleep mode.
### onUnhibernate
<code>_public_ _virtual_ **void onUnhibernate()**</code>

Callback when device is exiting low-power sleep mode.
### work
<code>_public_ _virtual_ **bool work()**</code>

Perform a chunk of background work.  Return true
if there is pending work or false if the service is
done working this cycle.

A service should be designed to function correctly no
matter how many times work is called per execution cycle.
Returning false is not a guarantee that work will not be
called again in a given execution cycle; rather, it is
a hint to the App execution engine that this service does
not have any more work to do.

If you only want to do work once per execution cycle, you should consider:

1) Moving your work into the execute() callback. execute() will only be
called once per execution cycle.

2) Set a "newCycle" flag in your execute() method and unset it after
doing one work cycle.  Only do your work if the newCycle flag is set.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Service
