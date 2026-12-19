//! Snapshots of a machine's state (docs/snapshots.md).
//!
//! A snapshot is not a description of a machine from which one could be built: the machine is
//! built as always (device, firmware, ROM, options), and the snapshot then overwrites the state
//! of every part of it in place. So one function per type, `Snap::snap`, both saves and loads:
//! a `Snapper` either writes what it visits or reads it back into the same place, and the two
//! cannot disagree on the order. Trait objects (a board's chips, its wiring) need nothing but the
//! trait as a supertrait; the graph of shared parts (`Arc<Mutex<…>>`) is the one the build made,
//! and each shared part is visited once, at its first handle.
//!
//! `#[derive(Snap)]` visits every field. What is not state is marked `#[snap(skip)]`: caches
//! rebuilt after a load (compiled code, decoded instructions), host handles, configuration.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, RwLock};

pub use emu_snap_derive::Snap;
// the derive names this crate by its path, also inside it
extern crate self as emu_snap;

/// State that a snapshot saves and loads in place.
pub trait Snap {
    /// Write this value to `s`, or read it from `s` over this value, whichever `s` does.
    fn snap(&mut self, s: &mut Snapper);
    /// A value to load into where a container grows on load (a queue that was longer when the
    /// snapshot was taken). `None` when the type cannot be made from nothing (a trait object):
    /// the load then fails with a message naming it.
    fn fresh() -> Option<Self> where Self: Sized { None }
    /// Visit a run of values; numbers override it to copy the run at once.
    fn snap_slice(items: &mut [Self], s: &mut Snapper) where Self: Sized { for i in items { i.snap(s); } }
}

/// State behind a shared handle (`Arc<Mutex<T>>`, `Rc<RefCell<T>>`): visited through `&self`.
pub trait SnapShared {
    fn snap_shared(&self, s: &mut Snapper);
}

/// Saves into a byte buffer, or loads from one. Errors are sticky: after the first, loads read
/// zeros and the error is reported by `finish`.
pub struct Snapper {
    loading: bool,
    buf: Vec<u8>,
    pos: usize,
    error: Option<String>,
    seen: HashSet<usize>,
    /// where each structure begins in a save, and its type (`traced_saver`)
    trace: Option<Vec<(usize, &'static str)>>,
}

/// Run-length coding of byte runs: chunks of this many bytes that are all one value take two.
const CHUNK: usize = 4096;

impl Snapper {
    pub fn saver() -> Snapper { Snapper { loading: false, buf: Vec::new(), pos: 0, error: None, seen: HashSet::new(), trace: None } }
    pub fn loader(data: Vec<u8>) -> Snapper { Snapper { loading: true, buf: data, pos: 0, error: None, seen: HashSet::new(), trace: None } }
    /// A saver that also notes where each structure begins and its type: to tell which part of
    /// two snapshots that should be equal differs (`map`).
    pub fn traced_saver() -> Snapper { Snapper { trace: Some(Vec::new()), ..Snapper::saver() } }
    /// The structures a traced save visited: (offset in the saved bytes, type name), in order.
    pub fn map(&self) -> &[(usize, &'static str)] { self.trace.as_deref().unwrap_or(&[]) }
    pub fn loading(&self) -> bool { self.loading }
    pub fn failed(&self) -> bool { self.error.is_some() }
    /// The first error, if any.
    pub fn error(&self) -> Option<&str> { self.error.as_deref() }
    /// Record an error (the first one is kept).
    pub fn fail(&mut self, msg: impl Into<String>) {
        if self.error.is_none() { self.error = Some(format!("{} (at byte {})", msg.into(), self.pos)); }
    }
    /// The saved bytes, or the error; a load that did not use up its bytes failed too.
    pub fn finish(self) -> Result<Vec<u8>, String> {
        if let Some(e) = self.error { return Err(e); }
        if self.loading && self.pos != self.buf.len() { return Err(format!("{} bytes of the snapshot were left over", self.buf.len() - self.pos)); }
        Ok(self.buf)
    }

    /// Copy raw bytes out (save) or in (load).
    pub fn raw(&mut self, bytes: &mut [u8]) {
        if !self.loading { self.buf.extend_from_slice(bytes); return; }
        if self.error.is_some() { bytes.fill(0); return; }
        match self.buf.get(self.pos..self.pos + bytes.len()) {
            Some(src) => { bytes.copy_from_slice(src); self.pos += bytes.len(); }
            None => { bytes.fill(0); self.fail("the snapshot ends early"); }
        }
    }
    fn byte(&mut self, v: u8) -> u8 { let mut b = [v]; self.raw(&mut b); b[0] }

    /// A structure's tag: saved, or checked against the saved one.
    pub fn tag(&mut self, tag: u32, name: &'static str) {
        if let Some(t) = &mut self.trace { t.push((self.buf.len(), name)); }
        let mut b = tag.to_le_bytes();
        self.raw(&mut b);
        if self.loading && self.error.is_none() && u32::from_le_bytes(b) != tag {
            self.fail(format!("the snapshot does not fit this machine at {name}"));
        }
    }
    /// An enum's variant: saves `current`, or returns the saved one.
    pub fn variant(&mut self, current: u32) -> u32 { let mut v = current; v.snap(self); v }
    /// A container's length: saves `current`, or returns the saved one (bounded by what is left,
    /// so that a damaged file cannot ask for all memory).
    pub fn len(&mut self, current: usize) -> usize {
        let mut n = current as u64;
        n.snap(self);
        if self.loading && n > ((self.buf.len() - self.pos.min(self.buf.len())) as u64 + 1) * CHUNK as u64 {
            self.fail(format!("a length of {n} does not fit the snapshot"));
            return 0;
        }
        n as usize
    }
    /// Whether the shared object at `ptr` is visited here for the first time. Both a save and a
    /// load visit it once, at its first handle; that the build made the same graph is checked.
    pub fn first_visit(&mut self, ptr: usize) -> bool {
        let first = self.seen.insert(ptr);
        let mut b = first as u8;
        b = self.byte(b);
        if self.loading && self.error.is_none() && (b != 0) != first { self.fail("the shared parts of the machine differ from the snapshot's"); }
        first
    }

    /// Bytes, run-length coded by chunk.
    fn bytes(&mut self, data: &mut [u8]) {
        for chunk in data.chunks_mut(CHUNK) {
            let uniform = !self.loading && chunk.iter().all(|&b| b == chunk[0]);
            let mut head = [uniform as u8, chunk[0]];
            if uniform { self.raw(&mut head); continue; }
            if !self.loading { self.raw(&mut head[..1]); self.raw(chunk); continue; }
            self.raw(&mut head[..1]);
            match head[0] {
                1 => { let v = self.byte(0); chunk.fill(v); }
                0 => self.raw(chunk),
                _ => { self.fail("bad byte run"); return; }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// numbers

macro_rules! number {
    ($($t:ty),*) => {$(
        impl Snap for $t {
            fn snap(&mut self, s: &mut Snapper) { let mut b = self.to_le_bytes(); s.raw(&mut b); *self = <$t>::from_le_bytes(b); }
            fn fresh() -> Option<Self> { Some(0 as $t) }
            fn snap_slice(items: &mut [Self], s: &mut Snapper) {
                const W: usize = std::mem::size_of::<$t>();
                let mut bytes: Vec<u8> = if s.loading { vec![0; items.len() * W] } else { items.iter().flat_map(|v| v.to_le_bytes()).collect() };
                s.bytes(&mut bytes);
                if s.loading { for (v, b) in items.iter_mut().zip(bytes.chunks_exact(W)) { *v = <$t>::from_le_bytes(b.try_into().unwrap()); } }
            }
        }
    )*};
}
number!(u16, u32, u64, u128, i8, i16, i32, i64, i128, f32, f64);

impl Snap for u8 {
    fn snap(&mut self, s: &mut Snapper) { let mut b = [*self]; s.raw(&mut b); *self = b[0]; }
    fn fresh() -> Option<Self> { Some(0) }
    fn snap_slice(items: &mut [Self], s: &mut Snapper) { s.bytes(items); }
}
impl Snap for usize {
    fn snap(&mut self, s: &mut Snapper) { let mut v = *self as u64; v.snap(s); *self = v as usize; }
    fn fresh() -> Option<Self> { Some(0) }
}
impl Snap for isize {
    fn snap(&mut self, s: &mut Snapper) { let mut v = *self as i64; v.snap(s); *self = v as isize; }
    fn fresh() -> Option<Self> { Some(0) }
}
impl Snap for bool {
    fn snap(&mut self, s: &mut Snapper) { let mut b = [*self as u8]; s.raw(&mut b); if b[0] > 1 { s.fail("bad bool"); } *self = b[0] == 1; }
    fn fresh() -> Option<Self> { Some(false) }
}
impl Snap for char {
    fn snap(&mut self, s: &mut Snapper) { let mut v = *self as u32; v.snap(s); *self = char::from_u32(v).unwrap_or_else(|| { s.fail("bad char"); '\0' }); }
    fn fresh() -> Option<Self> { Some('\0') }
}
impl Snap for () { fn snap(&mut self, _: &mut Snapper) {} fn fresh() -> Option<Self> { Some(()) } }
impl<T: ?Sized> Snap for std::marker::PhantomData<T> { fn snap(&mut self, _: &mut Snapper) {} fn fresh() -> Option<Self> { Some(std::marker::PhantomData) } }

macro_rules! nonzero {
    ($($t:ty: $p:ty),*) => {$(
        impl Snap for $t {
            fn snap(&mut self, s: &mut Snapper) { let mut v = self.get(); v.snap(s); match <$t>::new(v) { Some(n) => *self = n, None => s.fail("bad non-zero number") } }
        }
    )*};
}
nonzero!(std::num::NonZeroU32: u32, std::num::NonZeroU64: u64, std::num::NonZeroUsize: usize, std::num::NonZeroU16: u16, std::num::NonZeroU8: u8);

macro_rules! atomic {
    ($($t:ty: $p:ty),*) => {$(
        impl Snap for $t {
            fn snap(&mut self, s: &mut Snapper) { self.snap_shared(s) }
            fn fresh() -> Option<Self> { Some(<$t>::new(Default::default())) }
        }
        impl SnapShared for $t {
            fn snap_shared(&self, s: &mut Snapper) {
                use std::sync::atomic::Ordering::Relaxed;
                let mut v = self.load(Relaxed); v.snap(s); self.store(v, Relaxed);
            }
        }
    )*};
}
atomic!(std::sync::atomic::AtomicU8: u8, std::sync::atomic::AtomicU16: u16, std::sync::atomic::AtomicU32: u32, std::sync::atomic::AtomicU64: u64,
        std::sync::atomic::AtomicUsize: usize, std::sync::atomic::AtomicBool: bool, std::sync::atomic::AtomicI32: i32, std::sync::atomic::AtomicI64: i64);

impl Snap for std::time::Duration {
    fn snap(&mut self, s: &mut Snapper) {
        let (mut secs, mut nanos) = (self.as_secs(), self.subsec_nanos());
        secs.snap(s); nanos.snap(s);
        *self = std::time::Duration::new(secs, nanos.min(999_999_999));
    }
    fn fresh() -> Option<Self> { Some(Default::default()) }
}
/// The host's clock is no state of the machine: an `Instant` keeps the loading process's.
impl Snap for std::time::Instant {
    fn snap(&mut self, _: &mut Snapper) {}
    fn fresh() -> Option<Self> { Some(std::time::Instant::now()) }
}

// ---------------------------------------------------------------------------------------------
// text

impl Snap for String {
    fn snap(&mut self, s: &mut Snapper) {
        let mut bytes = std::mem::take(self).into_bytes();
        bytes.snap(s);
        *self = String::from_utf8(bytes).unwrap_or_else(|_| { s.fail("bad text"); String::new() });
    }
    fn fresh() -> Option<Self> { Some(String::new()) }
}
/// A name chosen from the program's own strings: loaded, it is kept when it is the same text and
/// leaked otherwise (there are few such names, and they change rarely).
impl Snap for &'static str {
    fn snap(&mut self, s: &mut Snapper) {
        let mut text = self.to_string();
        text.snap(s);
        if s.loading && text != *self { *self = Box::leak(text.into_boxed_str()); }
    }
    fn fresh() -> Option<Self> { Some("") }
}
/// A table from the program's own data: the build chose it, so a load only checks that this
/// build chose the same one.
impl<T: Snap + Clone + PartialEq + 'static> Snap for &'static [T] {
    fn snap(&mut self, s: &mut Snapper) {
        let mut v = self.to_vec();
        v.snap(s);
        if s.loading && v[..] != self[..] { s.fail(format!("a table of {} differs from the snapshot's", std::any::type_name::<T>())); }
    }
    fn fresh() -> Option<Self> { Some(&[]) }
}
impl Snap for Box<str> {
    fn snap(&mut self, s: &mut Snapper) { let mut t = self.to_string(); t.snap(s); if s.loading { *self = t.into_boxed_str(); } }
    fn fresh() -> Option<Self> { Some("".into()) }
}

// ---------------------------------------------------------------------------------------------
// containers

/// Grow or shrink a vector to the saved length, making new elements with `fresh`.
fn resize<T: Snap>(v: &mut Vec<T>, n: usize, s: &mut Snapper) {
    if n <= v.len() { v.truncate(n); return; }
    v.reserve(n - v.len());
    while v.len() < n {
        match T::fresh() {
            Some(t) => v.push(t),
            None => { s.fail(format!("cannot make a {} on load", std::any::type_name::<T>())); v.truncate(0); return; }
        }
    }
}

impl<T: Snap> Snap for Vec<T> {
    fn snap(&mut self, s: &mut Snapper) {
        let n = s.len(self.len());
        if s.loading { resize(self, n, s); if s.failed() { return; } }
        T::snap_slice(self, s);
    }
    fn fresh() -> Option<Self> { Some(Vec::new()) }
}
impl<T: Snap> Snap for Box<[T]> {
    fn snap(&mut self, s: &mut Snapper) {
        let n = s.len(self.len());
        if s.loading && n != self.len() {
            let mut v = std::mem::take(self).into_vec();
            resize(&mut v, n, s);
            *self = v.into_boxed_slice();
            if s.failed() { return; }
        }
        T::snap_slice(self, s);
    }
    fn fresh() -> Option<Self> { Some(Vec::new().into_boxed_slice()) }
}
impl<T: Snap> Snap for VecDeque<T> {
    fn snap(&mut self, s: &mut Snapper) {
        let n = s.len(self.len());
        if s.loading {
            let mut v: Vec<T> = std::mem::take(self).into();
            resize(&mut v, n, s);
            *self = v.into();
            if s.failed() { return; }
        }
        T::snap_slice(self.make_contiguous(), s);
    }
    fn fresh() -> Option<Self> { Some(VecDeque::new()) }
}
impl<T: Snap, const N: usize> Snap for [T; N] {
    fn snap(&mut self, s: &mut Snapper) { T::snap_slice(self, s) }
    fn fresh() -> Option<Self> {
        let v: Vec<T> = (0..N).map(|_| T::fresh()).collect::<Option<_>>()?;
        v.try_into().ok()
    }
}
impl<T: Snap> Snap for Option<T> {
    fn snap(&mut self, s: &mut Snapper) {
        let mut some = self.is_some();
        some.snap(s);
        if s.loading && some != self.is_some() {
            if !some { *self = None; return; }
            match T::fresh() {
                Some(t) => *self = Some(t),
                None => { s.fail(format!("cannot make a {} on load", std::any::type_name::<T>())); return; }
            }
        }
        if let Some(v) = self { v.snap(s); }
    }
    fn fresh() -> Option<Self> { Some(None) }
}
impl<T: Snap, E: Snap> Snap for Result<T, E> {
    fn snap(&mut self, s: &mut Snapper) {
        let mut ok = self.is_ok();
        ok.snap(s);
        if s.loading && ok != self.is_ok() {
            let made = if ok { T::fresh().map(Ok) } else { E::fresh().map(Err) };
            match made { Some(v) => *self = v, None => { s.fail(format!("cannot make a {} on load", std::any::type_name::<Self>())); return; } }
        }
        match self { Ok(v) => v.snap(s), Err(e) => e.snap(s) }
    }
}
impl<T: Snap> Snap for Box<T> {
    fn snap(&mut self, s: &mut Snapper) { (**self).snap(s) }
    fn fresh() -> Option<Self> { T::fresh().map(Box::new) }
}
/// `Snap` for boxes of a trait object (`snap_dyn!(dyn Part, dyn Part + Send)`, in the crate of the
/// trait, which has `Snap` as a supertrait): visited in place; a box of a trait object cannot be
/// made on load.
#[macro_export]
macro_rules! snap_dyn {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::Snap for ::std::boxed::Box<$t> {
            fn snap(&mut self, s: &mut $crate::Snapper) { $crate::Snap::snap(&mut **self, s) }
        }
    )*};
}
impl<T: Snap> Snap for std::ops::Range<T> {
    fn snap(&mut self, s: &mut Snapper) { self.start.snap(s); self.end.snap(s); }
    fn fresh() -> Option<Self> { Some(T::fresh()?..T::fresh()?) }
}
impl<T: Snap + Clone> Snap for std::ops::RangeInclusive<T> {
    fn snap(&mut self, s: &mut Snapper) {
        let (mut a, mut b) = (self.start().clone(), self.end().clone());
        a.snap(s); b.snap(s);
        *self = a..=b;
    }
    fn fresh() -> Option<Self> { Some(T::fresh()?..=T::fresh()?) }
}
impl<T: Snap> Snap for std::num::Wrapping<T> {
    fn snap(&mut self, s: &mut Snapper) { self.0.snap(s) }
    fn fresh() -> Option<Self> { Some(std::num::Wrapping(T::fresh()?)) }
}
impl<T: Snap + Copy> Snap for std::cell::Cell<T> {
    fn snap(&mut self, s: &mut Snapper) { self.get_mut().snap(s) }
    fn fresh() -> Option<Self> { Some(std::cell::Cell::new(T::fresh()?)) }
}
impl<T: Snap + Copy> SnapShared for std::cell::Cell<T> {
    fn snap_shared(&self, s: &mut Snapper) { let mut v = self.get(); v.snap(s); self.set(v); }
}

/// Sort map entries by their saved keys, so that a save is the same bytes every time.
fn sorted_keys<K: Snap + Clone>(keys: impl Iterator<Item = K>) -> Vec<K> {
    let mut keyed: Vec<(Vec<u8>, K)> = keys.map(|k| {
        let mut t = Snapper::saver();
        k.clone().snap(&mut t);
        (t.buf, k)
    }).collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, k)| k).collect()
}

impl<K: Snap + Clone + Eq + std::hash::Hash, V: Snap, H: std::hash::BuildHasher + Default> Snap for HashMap<K, V, H> {
    fn snap(&mut self, s: &mut Snapper) {
        let n = s.len(self.len());
        if !s.loading {
            for mut k in sorted_keys(self.keys().cloned()) {
                k.snap(s);
                self.get_mut(&k).unwrap().snap(s);
            }
            return;
        }
        // loading: the entries that are there already keep their values (they may hold what a
        // fresh value could not, like a trait object) and are loaded over
        let mut old = std::mem::take(self);
        for _ in 0..n {
            let Some(mut k) = K::fresh() else { s.fail(format!("cannot make a {} on load", std::any::type_name::<K>())); return; };
            k.snap(s);
            let mut v = match old.remove(&k).or_else(V::fresh) { Some(v) => v, None => { s.fail(format!("cannot make a {} on load", std::any::type_name::<V>())); return; } };
            v.snap(s);
            self.insert(k, v);
            if s.failed() { return; }
        }
    }
    fn fresh() -> Option<Self> { Some(HashMap::default()) }
}
impl<K: Snap + Clone + Ord, V: Snap> Snap for BTreeMap<K, V> {
    fn snap(&mut self, s: &mut Snapper) {
        let n = s.len(self.len());
        if !s.loading {
            for (k, v) in self.iter_mut() { k.clone().snap(s); v.snap(s); }
            return;
        }
        let mut old = std::mem::take(self);
        for _ in 0..n {
            let Some(mut k) = K::fresh() else { s.fail(format!("cannot make a {} on load", std::any::type_name::<K>())); return; };
            k.snap(s);
            let mut v = match old.remove(&k).or_else(V::fresh) { Some(v) => v, None => { s.fail(format!("cannot make a {} on load", std::any::type_name::<V>())); return; } };
            v.snap(s);
            self.insert(k, v);
            if s.failed() { return; }
        }
    }
    fn fresh() -> Option<Self> { Some(BTreeMap::new()) }
}
impl<K: Snap + Clone + Eq + std::hash::Hash, H: std::hash::BuildHasher + Default> Snap for HashSet<K, H> {
    fn snap(&mut self, s: &mut Snapper) {
        let n = s.len(self.len());
        if !s.loading { for mut k in sorted_keys(self.iter().cloned()) { k.snap(s); } return; }
        self.clear();
        for _ in 0..n {
            let Some(mut k) = K::fresh() else { s.fail(format!("cannot make a {} on load", std::any::type_name::<K>())); return; };
            k.snap(s);
            self.insert(k);
        }
    }
    fn fresh() -> Option<Self> { Some(HashSet::default()) }
}
impl<K: Snap + Clone + Ord> Snap for BTreeSet<K> {
    fn snap(&mut self, s: &mut Snapper) {
        let n = s.len(self.len());
        if !s.loading { for k in self.iter() { k.clone().snap(s); } return; }
        self.clear();
        for _ in 0..n {
            let Some(mut k) = K::fresh() else { s.fail(format!("cannot make a {} on load", std::any::type_name::<K>())); return; };
            k.snap(s);
            self.insert(k);
        }
    }
    fn fresh() -> Option<Self> { Some(BTreeSet::new()) }
}

macro_rules! tuple {
    ($($n:tt $t:ident),*) => {
        impl<$($t: Snap),*> Snap for ($($t,)*) {
            fn snap(&mut self, s: &mut Snapper) { $(self.$n.snap(s);)* }
            fn fresh() -> Option<Self> { Some(($($t::fresh()?,)*)) }
        }
    };
}
tuple!(0 A);
tuple!(0 A, 1 B);
tuple!(0 A, 1 B, 2 C);
tuple!(0 A, 1 B, 2 C, 3 D);
tuple!(0 A, 1 B, 2 C, 3 D, 4 E);
tuple!(0 A, 1 B, 2 C, 3 D, 4 E, 5 F);
tuple!(0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G);
tuple!(0 A, 1 B, 2 C, 3 D, 4 E, 5 F, 6 G, 7 H);

// ---------------------------------------------------------------------------------------------
// shared handles: visited once, at the first handle the traversal meets

impl<T: Snap + ?Sized> SnapShared for Mutex<T> {
    fn snap_shared(&self, s: &mut Snapper) { self.lock().unwrap_or_else(|e| e.into_inner()).snap(s) }
}
impl<T: Snap> Snap for Mutex<T> {
    fn snap(&mut self, s: &mut Snapper) { self.get_mut().unwrap_or_else(|e| e.into_inner()).snap(s) }
    fn fresh() -> Option<Self> { Some(Mutex::new(T::fresh()?)) }
}
impl<T: Snap + ?Sized> SnapShared for RwLock<T> {
    fn snap_shared(&self, s: &mut Snapper) { self.write().unwrap_or_else(|e| e.into_inner()).snap(s) }
}
impl<T: Snap + ?Sized> SnapShared for std::cell::RefCell<T> {
    fn snap_shared(&self, s: &mut Snapper) { self.borrow_mut().snap(s) }
}
impl<T: Snap> Snap for std::cell::RefCell<T> {
    fn snap(&mut self, s: &mut Snapper) { self.get_mut().snap(s) }
    fn fresh() -> Option<Self> { Some(std::cell::RefCell::new(T::fresh()?)) }
}
/// How the target of an `Arc` is visited: state behind a lock is visited once, at the first
/// handle met (`SnapShared`); a value nobody changes in place (a frame handed around) is saved
/// by value and loaded as a new `Arc`.
pub trait SnapArc {
    fn snap_arc(this: &mut Arc<Self>, s: &mut Snapper);
    /// An `Arc` to load into where a container grows on load.
    fn fresh_arc() -> Option<Arc<Self>> { None }
}
impl<T: SnapShared + ?Sized> SnapArc for T {
    fn snap_arc(this: &mut Arc<Self>, s: &mut Snapper) {
        if s.first_visit(Arc::as_ptr(this) as *const () as usize) { (**this).snap_shared(s); }
    }
}
impl<T: Snap + Clone> SnapArc for Vec<T> {
    fn snap_arc(this: &mut Arc<Self>, s: &mut Snapper) {
        if s.loading { let mut v = Vec::new(); v.snap(s); *this = Arc::new(v); } else { (**this).clone().snap(s); }
    }
    fn fresh_arc() -> Option<Arc<Self>> { Some(Arc::new(Vec::new())) }
}
impl<T: Snap + Clone> SnapArc for [T] {
    fn snap_arc(this: &mut Arc<Self>, s: &mut Snapper) {
        let mut v = this.to_vec();
        v.snap(s);
        if s.loading { *this = v.into(); }
    }
}
impl SnapArc for str {
    fn snap_arc(this: &mut Arc<Self>, s: &mut Snapper) {
        let mut v = this.to_string();
        v.snap(s);
        if s.loading { *this = v.into(); }
    }
}
impl<T: SnapArc + ?Sized> Snap for Arc<T> {
    fn snap(&mut self, s: &mut Snapper) { T::snap_arc(self, s) }
    fn fresh() -> Option<Self> { T::fresh_arc() }
}
impl<T: SnapShared + ?Sized> Snap for std::rc::Rc<T> {
    fn snap(&mut self, s: &mut Snapper) {
        if s.first_visit(std::rc::Rc::as_ptr(self) as *const () as usize) { (**self).snap_shared(s); }
    }
}

/// For `#[snap(with = "emu_snap::fixed")]`: a container whose elements cannot be made on load (a
/// list of trait objects the build put there): its length must be the saved one.
pub fn fixed<T: Snap>(v: &mut Vec<T>, s: &mut Snapper) {
    let n = s.len(v.len());
    if n != v.len() { s.fail(format!("{} elements of {} where the snapshot has {n}", v.len(), std::any::type_name::<T>())); return; }
    for x in v.iter_mut() { x.snap(s); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Snap, Debug, PartialEq, Default, Clone)]
    struct Plain { a: u32, b: Vec<u8>, c: Option<String>, d: [u16; 3] }
    #[derive(Snap, Debug, PartialEq, Clone)]
    enum Kind { Idle, Busy(u32, bool), Named { name: String, at: u64 } }
    #[derive(Snap, Default)]
    #[snap(default)]
    struct WithCache { state: u64, #[snap(skip)] cache: Vec<u32> }
    trait Part: Snap { fn poke(&mut self); }
    #[derive(Snap)]
    struct Led { on: bool }
    impl Part for Led { fn poke(&mut self) { self.on = !self.on; } }
    snap_dyn!(dyn Part);
    #[derive(Snap)]
    struct Board { parts: Vec<Arc<Mutex<dyn Part>>>, again: Arc<Mutex<dyn Part>>, kinds: Vec<Kind>, map: HashMap<u32, Plain> }

    fn round<T: Snap>(from: &mut T, into: &mut T) {
        let mut s = Snapper::saver();
        from.snap(&mut s);
        let bytes = s.finish().unwrap();
        let mut l = Snapper::loader(bytes);
        into.snap(&mut l);
        l.finish().unwrap();
    }

    #[test]
    fn a_structure_loads_over_another_and_grows_its_containers() {
        let mut a = Plain { a: 7, b: vec![1; 10000], c: Some("x".into()), d: [1, 2, 3] };
        let mut b = Plain::default();
        round(&mut a, &mut b);
        assert_eq!(a, b);
        let mut k = vec![Kind::Busy(3, true), Kind::Named { name: "n".into(), at: 9 }, Kind::Idle];
        let mut l = vec![Kind::Idle];
        round(&mut k, &mut l);
        assert_eq!(k, l);
        let mut w = vec![WithCache { state: 5, cache: vec![1] }];
        let mut v: Vec<WithCache> = Vec::new();
        round(&mut w, &mut v);
        assert_eq!((v[0].state, v[0].cache.len()), (5, 0));
    }

    #[test]
    fn shared_parts_are_visited_once_and_keep_their_graph() {
        let make = |on: bool| {
            let led: Arc<Mutex<dyn Part>> = Arc::new(Mutex::new(Led { on }));
            Board { parts: vec![led.clone()], again: led, kinds: vec![], map: HashMap::from([(1, Plain::default()), (2, Plain { a: 2, ..Default::default() })]) }
        };
        let (mut a, mut b) = (make(true), make(false));
        round(&mut a, &mut b);
        b.parts[0].lock().unwrap().poke();
        let mut s = Snapper::saver();
        b.again.lock().unwrap().snap(&mut s);
        assert_eq!(s.finish().unwrap()[4], 0, "one LED behind both handles, loaded on, poked off");
        assert_eq!(b.map[&2].a, 2);
    }

    #[test]
    fn a_snapshot_of_another_shape_is_refused() {
        let mut s = Snapper::saver();
        Plain::default().snap(&mut s);
        let mut l = Snapper::loader(s.finish().unwrap());
        WithCache::default().snap(&mut l);
        assert!(l.finish().unwrap_err().contains("does not fit"));
    }
}
