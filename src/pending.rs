// Temporary handoff only. Scheduled updates themselves belong to Horizon.
use std::collections::{HashMap,HashSet,VecDeque};
use std::sync::{LazyLock,Mutex};
type Pos=[i32;3];
#[derive(Default)]
struct Batch {
    order: VecDeque<Pos>,
    queued: HashSet<Pos>,
}
static PENDING: LazyLock<Mutex<HashMap<&'static str,Batch>>> =
    LazyLock::new(||Mutex::new(HashMap::new()));
pub fn push(dim:&'static str,p:Pos) {
    let mut all=PENDING.lock().unwrap_or_else(|e|e.into_inner());
    let b=all.entry(dim).or_default();
    if b.queued.insert(p) { b.order.push_back(p); }
}
pub fn take(dim:&'static str)->Vec<Pos> {
    let mut all=PENDING.lock().unwrap_or_else(|e|e.into_inner());
    let Some(b)=all.get_mut(dim) else {return Vec::new()};
    let n=b.order.len().min(1024);
    let work:Vec<_>=b.order.drain(..n).collect();
    for p in &work { b.queued.remove(p); }
    if b.order.is_empty() {all.remove(dim);}
    work
}
#[cfg(test)]
#[test]
fn handoff() {
    for x in 0..1200 { push("a",[x,0,0]);push("a",[x,0,0]); }
    push("b",[2,0,0]);
    assert_eq!(take("a").len(),1024);
    assert_eq!(take("b"),vec![[2,0,0]]);
    assert_eq!(take("a").len(),176);
    assert!(take("a").is_empty());
}

// A one-shot wakeup may reach the loop after its chunk has gone away.
// Keep only coordinates, never fluid volumes or references to the old world.
type Parked=HashMap<&'static str,HashMap<[i32;2],HashSet<Pos>>>;
static SLEEPING:LazyLock<Mutex<Parked>>=LazyLock::new(||Mutex::new(HashMap::new()));
pub fn park(dim:&'static str,p:Pos) {
    SLEEPING.lock().unwrap_or_else(|e|e.into_inner()).entry(dim).or_default()
        .entry([p[0]>>4,p[2]>>4]).or_default().insert(p);
}
pub fn loaded(dim:&str,chunk:[i32;2]) {
    let mut map=SLEEPING.lock().unwrap_or_else(|e|e.into_inner());
    let Some(&key)=map.get_key_value(dim).map(|(k,_)|k) else {return;};
    let Some(work)=map.get_mut(dim).and_then(|m|m.remove(&chunk)) else {return;};
    drop(map);
    for p in work {push(key,p);}
}
pub fn clear() {
    SLEEPING.lock().unwrap_or_else(|e|e.into_inner()).clear();
    PENDING.lock().unwrap_or_else(|e|e.into_inner()).clear();
}
#[cfg(test)]
#[test]
fn negative_chunks() {
    let p=[-1,64,-17];
    park("c",p);
    loaded("c",[0,-1]);
    assert!(take("c").is_empty());
    loaded("c",[-1,-2]);
    assert_eq!(take("c"),vec![p]);
}
