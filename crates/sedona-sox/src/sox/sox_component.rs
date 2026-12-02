//! Port of `sedona.sox.SoxComponent`.  Owner: track (c).
//!
//! # Identity and sharing
//!
//! A component is shared as `Arc<SoxComponent>`: the client's cache, the caller and the
//! listeners hold the same object, and the tests compare components by identity
//! (`ca.parent() == capp`), which is `Arc::ptr_eq` here.  As in Java it holds its client
//! strongly, so a component keeps its client alive after the last `SoxClient` handle is
//! dropped.  The resulting cycle (client cache -> component -> client) is broken when the
//! session closes (`SoxExchange::close` replaces the cache), the same point where the
//! original's receiver thread stops keeping the client reachable.
//!
//! # State
//!
//! `id`, `type` and the client never change.  Everything else (`name`, `parent`,
//! `children`, `links`, `permissions`, `subscription`, the slot values, the listener) is
//! written by the caller's thread *and* the `SoxReceiver` thread, so it lives in one
//! [`SoxComponentState`] behind a mutex.  The state implements [`sedona::Component`], so the
//! inherited Java getters read as `comp.lock().get_int_named("status")`.
//!
//! The mutex is held only to read or write state: never across a network call, a listener
//! callback ([`SoxComponent::fire_changed`] runs after it is released) or a cache operation
//! (`set_children` computes the removed ids under the lock and removes them from the cache
//! after releasing it, then stores the new children).  Two component locks are never held at once.

use super::{SoxClient, SoxComponentListener};
use super::sox_client::SoxClientShared;
use super::SoxException;
use crate::error::{Error, Result};
use sedona::component::ComponentBase;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use sedona::{Component, Link, Type};
use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard};

/// SoxComponent represents a remote Sedona component being accessed over a SoxClient
/// session.
pub struct SoxComponent {
    /// `final SoxClient client`; `None` for a component made by a client-less `SoxUtil`.
    pub(crate) client: Option<Arc<SoxClientShared>>,
    pub(crate) id: i32,
    pub(crate) state: Mutex<SoxComponentState>,
}

/// The mutable half of a [`SoxComponent`]; see the module documentation.
pub struct SoxComponentState {
    /// The type and slot values (`sedona.Component`'s fields).
    pub(crate) base: ComponentBase,
    /// Copy of the component's id, for `Component::id`.
    pub(crate) id: i32,
    /// `null` until the tree is loaded (or for a component made with `new`).
    pub(crate) name: Option<String>,
    pub(crate) parent: i32,
    pub(crate) subscription: i32,
    pub(crate) links: Vec<Link>,
    pub(crate) children: Vec<i32>,
    pub(crate) permissions: i32,
    /// `public SoxComponentListener listener`
    pub(crate) listener: Option<Arc<dyn SoxComponentListener>>,
}

impl Component for SoxComponentState {
    fn base(&self) -> &ComponentBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut ComponentBase {
        &mut self.base
    }
    fn id(&self) -> i32 {
        self.id
    }
    /// A `null` name prints as `null`, as Java string concatenation does.
    fn name(&self) -> String {
        self.name.clone().unwrap_or_else(|| "null".to_string())
    }
    fn links(&self) -> Vec<Link> {
        self.links.clone()
    }
}

impl SoxComponent {
    pub const TREE: i32 = 0x01;
    pub const CONFIG: i32 = 0x02;
    pub const RUNTIME: i32 = 0x04;
    pub const LINKS: i32 = 0x08;

    /// Public constructor for testing only - always load from SoxClient.
    pub fn new(client: &SoxClient, id: i32, type_: Type) -> Arc<SoxComponent> {
        SoxComponent::with_client(Some(client.0.clone()), id, type_)
    }

    /// The constructor with the client the component keeps (`None` for components made by
    /// a client-less `SoxUtil`).
    pub(crate) fn with_client(client: Option<Arc<SoxClientShared>>, id: i32, type_: Type) -> Arc<SoxComponent> {
        Arc::new(SoxComponent {
            client,
            id,
            state: Mutex::new(SoxComponentState {
                base: ComponentBase::new(type_),
                id,
                name: None,
                parent: 0,
                subscription: 0,
                links: Vec::new(),
                children: Vec::new(),
                permissions: 0,
                listener: None,
            }),
        })
    }

    /// Lock the mutable state (slot values, tree, links...).
    pub fn lock(&self) -> MutexGuard<'_, SoxComponentState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Get associated SoxClient being used to access this remote representation of a
    /// component (`None` for a component made by a client-less `SoxUtil`).
    pub fn client(&self) -> Option<SoxClient> {
        self.client.clone().map(SoxClient)
    }

    /// The client or the original's `NullPointerException`.
    fn client_or_npe(&self) -> Result<SoxClient> {
        self.client().ok_or_else(|| Error::null_pointer("Cannot invoke a method because \"this.client\" is null"))
    }

    /// Get the id which identifies this component in its app.
    pub fn id(&self) -> i32 {
        self.id
    }

    /// The component's type (`Component.type`).
    pub fn type_(&self) -> Type {
        self.lock().base.type_.clone()
    }

    /// Get the component name which is unique with its parent.
    pub fn name(&self) -> Option<String> {
        self.lock().name.clone()
    }

    /// Get the parent id.
    pub fn parent_id(&self) -> i32 {
        self.lock().parent
    }

    /// Get my parent component.  If this is the first time the parent has been accessed,
    /// then method will block to perform a network call.  `None` for the app (id 0).
    /// Failures are `SoxException("Cannot read parent", cause)`.
    pub fn parent(self: &Arc<Self>) -> Result<Option<Arc<SoxComponent>>> {
        if self.id == 0 {
            return Ok(None);
        }
        let parent = self.parent_id();
        self.client_or_npe()
            .and_then(|c| c.load(parent))
            .map_err(|e| wrap_exception("Cannot read parent", e))
    }

    /// Get the children ids.
    pub fn children_ids(&self) -> Vec<i32> {
        self.lock().children.clone()
    }

    /// Get list of this component's children.  If the children have not been loaded yet,
    /// then this method will block to perform one or more network calls.  Children that
    /// fail to load are dropped from the list (and from `children_ids`).  Failures are
    /// `SoxException("Cannot read children", cause)`.
    pub fn children(self: &Arc<Self>) -> Result<Vec<Arc<SoxComponent>>> {
        let ids = self.children_ids();
        let comps = self
            .client_or_npe()
            .and_then(|c| c.load_checked(&ids, false))
            .map_err(|e| wrap_exception("Cannot read children", e))?;
        let errors = comps.iter().any(|c| c.is_none());
        let comps: Vec<Arc<SoxComponent>> = comps.into_iter().flatten().collect();
        if errors {
            // the children array on client side doesn't match the reality of the server,
            // so ignore the children ids in error; save away the ids we are using now
            self.lock().children = comps.iter().map(|c| c.id).collect();
        }
        Ok(comps)
    }

    /// Lookup a child by its simple name (loads the children first).
    pub fn child(self: &Arc<Self>, name: &str) -> Result<Option<Arc<SoxComponent>>> {
        Ok(self.children()?.into_iter().find(|k| k.name().as_deref() == Some(name)))
    }

    /// Get the list of links into and out of this component.
    pub fn links(&self) -> Vec<Link> {
        self.lock().links.clone()
    }

    /// Return the permissions bitmask which defines what the current client has access to
    /// do on this component.  This value is available after tree load, and defaults to
    /// zero until then.
    pub fn permissions(&self) -> i32 {
        self.lock().permissions
    }

    /// `setChildren(int[])`: children that disappeared are removed from the client's cache
    /// (with their descendants), then the children are replaced.  The original does both
    /// while holding the component's (reentrant) monitor; here the removed ids are computed
    /// under the state lock and the lock is released for the cache removal (which reads
    /// this component's children again, as the original's recursion does), then the new
    /// children are stored.  A failing removal (`StackOverflowError` on a cyclic tree)
    /// leaves the old children in place, as in the original.
    pub(crate) fn set_children(&self, new_children: Vec<i32>) -> Result<()> {
        let removed: Vec<i32> = {
            let st = self.lock();
            let set: HashSet<i32> = new_children.iter().copied().collect();
            st.children.iter().copied().filter(|c| !set.contains(c)).collect()
        };
        if !removed.is_empty() {
            if let Some(client) = self.client() {
                for id in removed {
                    if let Some(c) = client.cache(id) {
                        client.cache_remove(&c)?;
                    }
                }
            }
        }
        self.lock().children = new_children;
        Ok(())
    }

    pub(crate) fn add_child(&self, child: i32) {
        let mut st = self.lock();
        if !st.children.contains(&child) {
            st.children.push(child);
        }
    }

    /// `ArrayUtil.removeOne`: removes the first occurrence.
    pub(crate) fn remove_child(&self, child: i32) {
        let mut st = self.lock();
        if let Some(i) = st.children.iter().position(|&c| c == child) {
            st.children.remove(i);
        }
    }

    /// Get the bitmask of what is subscribed or 0 if not subscribed at all.  If the
    /// SoxClient's watch was subscribed with allTreeEvents then the TREE bit is always set.
    pub fn subscription(&self) -> i32 {
        let all_tree = self.client.as_ref().is_some_and(|c| c.all_tree_events.load(Ordering::SeqCst));
        self.lock().subscription | if all_tree { SoxComponent::TREE } else { 0 }
    }

    /// The raw `subscription` field (without the allTreeEvents bit).
    pub(crate) fn raw_subscription(&self) -> i32 {
        self.lock().subscription
    }

    /// The listener (`public SoxComponentListener listener`).
    pub fn listener(&self) -> Option<Arc<dyn SoxComponentListener>> {
        self.lock().listener.clone()
    }

    /// `c.listener = l`
    pub fn set_listener(&self, listener: Option<Arc<dyn SoxComponentListener>>) {
        self.lock().listener = listener;
    }

    /// Fire a changed event on the listener (errors in the listener are printed).  Must be
    /// called without the state lock held.
    pub fn fire_changed(self: &Arc<Self>, mask: i32) {
        if let Some(l) = self.listener() {
            super::catch_throwable(|| l.changed(self, mask));
        }
    }

    /// `dump()` to stdout: `type id name` then `  slot = value` per property.
    pub fn dump(&self) {
        let mut out = Vec::new();
        let _ = self.dump_to(&mut out);
        let stdout = std::io::stdout();
        let mut lock = stdout.lock();
        let _ = lock.write_all(&out);
        let _ = lock.flush();
    }

    /// `dump(PrintWriter)`
    pub fn dump_to(&self, out: &mut dyn Write) -> std::io::Result<()> {
        let st = self.lock();
        let type_ = st.base.type_.clone();
        writeln!(out, "{} {} {}", type_.qname, self.id, Component::name(&*st))?;
        for slot in type_.slots() {
            if slot.is_prop() {
                match st.get(&slot) {
                    Some(v) => writeln!(out, "  {} = {}", slot.name, v)?,
                    None => writeln!(out, "  {} = null", slot.name)?,
                }
            }
        }
        out.flush()
    }
}

impl std::fmt::Display for SoxComponent {
    /// `Component.toString()`: `qname[id name]`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.lock().to_display_string())
    }
}

/// `catch (Exception e) { throw new SoxException(msg, e); }`: a `java.lang.Error` (the
/// `StackOverflowError` of `SoxClient::cache_remove`) is not an `Exception`, so it passes
/// through unwrapped.
fn wrap_exception(msg: &str, e: Error) -> Error {
    if e.is_jvm_error() {
        e
    } else {
        Error::Sox(SoxException::with_cause(msg, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_exception_passes_jvm_errors_through() {
        let e = wrap_exception("Cannot read children", Error::stack_overflow());
        assert!(e.is_jvm_error());
        assert_eq!(e.to_java_string(), "java.lang.StackOverflowError");

        let e = wrap_exception("Cannot read parent", Error::null_pointer("x"));
        assert!(matches!(e, Error::Sox(_)));
        assert!(e.to_java_string().contains("Cannot read parent"), "{}", e.to_java_string());
    }
}
