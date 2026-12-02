[![Sedona](../../logo.png)](/)
# App
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > App

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      sys::App
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>App</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/database.png&#x22;, palette=false]</code>


App encapsulates an application database which includes
the list of available Types, the Component instances,
their configuration, and the Links.

---
## Fields
<dl>
### appName
<code>_public_ _inline_ _property_ **[Buf](/api/sys/Buf) appName** [asStr, config, max=16]</code>

Name of the app, up to 15 ASCII chars long
### backupAppName
<code>_public_ _static_ _const_ _define_ **[Str](/api/sys/Str) backupAppName**</code>
### comps
<code>_public_ **[Component](/api/sys/Component)[] comps**</code>

List of application component indexed by
id (may be sparse with null items).
### compsLen
<code>_public_ **int compsLen**</code>

Size of the components array
### cycleCount
<code>_public_ **long cycleCount**</code>

This counter is incremented at the start of each engine cycle
### deviceName
<code>_public_ _inline_ _property_ **[Buf](/api/sys/Buf) deviceName** [asStr, config, max=16]</code>

Logical name for the device, up to 15 ASCII chars long
### guardTime
<code>_public_ _property_ **int guardTime** [unit=&#x22;millisecond&#x22;, config]</code>

Time before the end of the scan period in which no new services work
should be started in order to allow work in progress to finish before
the end of scan.
### hibernationResetsSteadyState
<code>_public_ _property_ **bool hibernationResetsSteadyState** [config]</code>

If true, when the App returns from hibernation then the
steady state will be reset and the App will not return
to steady state until timeToSteadyState has elapsed.
### kitIdMap
<code>_public_ **int[] kitIdMap**</code>
### lastEndWork
<code>_public_ **long lastEndWork**</code>

Timestamp of end of service's work (also start of sleep time).  This timestamp
corresponds to the PREVIOUS scan.

```
    lastEndWork - lastStartWork = work time of previous scan
```
### lastStartExec
<code>_public_ **long lastStartExec**</code>

Cache of the timestamp of the start of the component tree execution of
the PREVIOUS scan.  It is intended that that timing statistics to be computed
within the execute method of a component dropped into the component tree, so
we need to cache the start of the last component tree execution.  Also marks
the time that sleep ends on previous scan.

```
    lastStartWork - lastStartExec = execution time of previous scan
```
### lastStartWork
<code>_public_ **long lastStartWork**</code>

Timestamp of start of service work (also marks the end of component tree execution). If
timing statistics computed during component tree execution, this timestamp
corresponds to the PREVIOUS scan.

```
    lastEndWork - lastStartWork = work time of previous scan
```
### log
<code>_public_ _static_ _const_ _define_ **[Log](/api/sys/Log) log**</code>

Application level logging
### newStartExec
<code>_public_ **long newStartExec**</code>

End of previous scan sleep time is also the start of a new component tree execution
This marks start of he CURRENT scan, such that:

```
    newStartExec - lastStartExec = scan time of PREVIOUS scan
```
### platform
<code>_public_ **[PlatformService](/api/sys/PlatformService) platform**</code>

PlatformService installed in this application
### scanPeriod
<code>_public_ _property_ **int scanPeriod** [unit=&#x22;millisecond&#x22;, config]</code>

Scan cycle period in milliseconds.
### services
<code>_public_ **[Service](/api/sys/Service) services**</code>

Linked list of services
### timeToSteadyState
<code>_public_ _property_ **int timeToSteadyState** [unit=&#x22;millisecond&#x22;, config]</code>

Time from app start to steady state, in milliseconds.
### watches
<code>_public_ _inline_ **[Watch](/api/sys/Watch)[] watches**</code>

This array references the active watches by referencing
the application specific subclasses currently open.

---
## Methods
### add
<code>_public_ **[Component](/api/sys/Component) add([Component](/api/sys/Component) parent, [Str](/api/sys/Str) name, [Type](/api/sys/Type) t)**</code>

Add a component to the application.
Return the new Component on success, null on failure.
### addLink
<code>_public_ **[Link](/api/sys/Link) addLink([Component](/api/sys/Component) from, [Slot](/api/sys/Slot) fromSlot, [Component](/api/sys/Component) to, [Slot](/api/sys/Slot) toSlot)**</code>

Add a new Link into the application by registering it in both
the "to" and "from" component's linked-list of Links.  Return
the new Link or null on error.
### backup
<code>_public_ **void backup()**</code>

Backup application
### cleanupApp
<code>_public_ **void cleanupApp()**</code>

Free all the dynamic memory associated with
this application.
### closeWatch
<code>_public_ **void closeWatch([Watch](/api/sys/Watch) watch)**</code>

Close the specific watch by freeing its id to be used
again and setting its closed field to false.
### getFirstChildOfType
<code>_public_ **[Component](/api/sys/Component) getFirstChildOfType([Component](/api/sys/Component) parent, [Type](/api/sys/Type) t)**</code>

Gets first child component of a given type.
Returns null if no objects found, otherwise returns
a Component
### getNextSiblingOfType
<code>_public_ **[Component](/api/sys/Component) getNextSiblingOfType([Component](/api/sys/Component) component, [Type](/api/sys/Type) t)**</code>

Gets next sibling of a component that is of type t.
Returns null if end of sibling list is reached without finding one.
### hibernate
<code>_public_ _action_ **void hibernate()** [confirmRequired]</code>

Action to request hibernation.  Current execute loop will
complete and all services will get a chance to work before
hibernation occurs
### initApp
<code>_public_ **bool initApp(int initCompsLen)**</code>

Prepare the applications data structures to begin
configuration.
### initWatches
<code>_public_ **void initWatches([Watch](/api/sys/Watch)[] subclasses)**</code>

Each service which uses watches, should call this
method on startup with it's service specific array
of Watch subclasses.
### isRunning
<code>_public_ **bool isRunning()**</code>

Is the application currently running
### isSteadyState
<code>_public_ **bool isSteadyState()**</code>

Has the application reached steady state (as defined by timeToSteadyState)
### load
<code>_public_ **int load()**</code>

Load the application from persistent storage
### loadApp
<code>_public_ **int loadApp([InStream](/api/sys/InStream) in)**</code>

Load the app from a binary format input stream.
Return 0 on success or non-zero on error.
### loadFile
<code>_public_ **int loadFile([Str](/api/sys/Str) name)**</code>
### loadSchema
<code>_public_ **bool loadSchema([InStream](/api/sys/InStream) in)**</code>

Check that the schema on the input stream matches
the schema of the current runtime.

In this version, we allow the app to depend on fewer kits than 
the scode, as long as all the app's kits are in the scode.
### lookup
<code>_public_ **[Component](/api/sys/Component) lookup(int id)**</code>

Lookup a component by id or null.
### lookupLink
<code>_public_ **[Link](/api/sys/Link) lookupLink(int fromCompId, int fromSlotId, int toCompId, int toSlotId)**</code>

Find a link with the specified from and to
ids or return null if not found.
### lookupService
<code>_public_ **[Service](/api/sys/Service) lookupService([Type](/api/sys/Type) type)**</code>

Lookup a service by type (or base type).  Return
null if there are no registered services which
implement the specified type.
### maxId
<code>_public_ **int maxId()**</code>

Get the maximum component id used by the application.
### openWatch
<code>_public_ **[Watch](/api/sys/Watch) openWatch([Watch](/api/sys/Watch)[] subclasses)**</code>

Allocate a watch for a service using watches.  The service
should pass in its service specific array of Watch subclasses.
If a watch is opened then it is reserved, its closed field is
set to false, and the subclass instance is returned.  If all
the watches are currently open, then return null.
### quit
<code>_public_ _action_ **void quit()** [confirmRequired]</code>

Save the application and then exit the main loop.
### reboot
<code>_public_ _action_ **void reboot()** [confirmRequired]</code>

Action to invoke Platform.reboot.
### remove
<code>_public_ **bool remove([Component](/api/sys/Component) c)**</code>

Remove the specified component and free it's memory.
This method automatically recursively removes any children
of the component first.  Return true on success, false on
failure.
### removeLink
<code>_public_ **bool removeLink([Link](/api/sys/Link) link)**</code>

Remove a Link from the application by unregistering it from both
the "to" and "from" component's list linked of Links.  Return
true on success, false on failure.
### restart
<code>_public_ _action_ **void restart()** [confirmRequired]</code>

Action to invoke Platform.restart.
### resumeApp
<code>_public_ **int resumeApp()**</code>

Run this application - right now this is a
simple round robin execution.
### runApp
<code>_public_ **int runApp()**</code>

Run this application - right now this is a
simple round robin execution.
### save
<code>_public_ _action_ **void save()**</code>

Backup old application and save running application
back to persistent storage
### saveApp
<code>_public_ **int saveApp([OutStream](/api/sys/OutStream) out)**</code>

Save the app in binary format to the output stream:

```
  app
  {
    u4           magic 0x73617070 "sapp"
    u4           version 0x0002 0.2
    Schema       schema
    Component[]  comps
    u2           0xffff end of comps marker
    Link[]       links
    u2           0xffff end of links marker
    u1           '.' end of app marker
  }
```

Return 0 on success, non-zero on failure.
### saveRunningApp
<code>_public_ **void saveRunningApp()**</code>

Save the application back to persistent storage
### saveSchema
<code>_public_ **void saveSchema([OutStream](/api/sys/OutStream) out)**</code>

Schema is the list of kit names and checksums:

```
  schema
  {
    u1  count
    kits[count]
    {
      str  name
      u4   checksum
    }
  }
```
### startApp
<code>_public_ **int startApp([Str](/api/sys/Str)[] args, int argsLen)**</code>

Start all the components.  Return 0 on success,
error code on failure.
### stopApp
<code>_public_ **void stopApp()**</code>

Stop all the components.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > App
