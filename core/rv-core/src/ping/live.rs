use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use rv_config::{Outbound, OutboundKind, Profile};
use sha2::{Digest, Sha256};
use tokio::sync::{mpsc, oneshot};

use super::{Mode, ProbeUrl, probe_once, probe_twice};
use crate::{Error, Proxy};

type Key = [u8; 32];
type ResultTime = Result<Option<Duration>, Error>;

struct Request {
    url: ProbeUrl,
    warm: bool,
    reply: oneshot::Sender<ResultTime>,
}

static ACTIVE: LazyLock<Mutex<HashMap<Key, mpsc::Sender<Request>>>> = LazyLock::new(Default::default);

fn route_key(profile: &Profile, outbound: &Outbound) -> Option<Key> {
    if !matches!(outbound.kind, OutboundKind::Plugin { .. }) && outbound.stream.sockopt.dialer_proxy.is_none() {
        return None;
    }
    let mut route = Vec::new();
    let mut tunnel = false;
    let mut ob = outbound;
    loop {
        if route.len() >= profile.outbounds.len() {
            return None;
        }
        route.push(ob);
        if let OutboundKind::Plugin { protocol, .. } = &ob.kind
            && crate::plugin::for_protocol(protocol).is_some_and(|p| p.manifest.kind == crate::plugin::manifest::Kind::Tunnel)
        {
            tunnel = true;
        }
        let Some(next) = ob.stream.sockopt.dialer_proxy.as_deref() else { break };
        ob = profile.outbound(next)?;
    }
    tunnel.then(|| Sha256::digest(format!("{route:?}").as_bytes()).into())
}

#[must_use]
pub struct LiveProbes(Vec<(Key, mpsc::Sender<Request>, tokio::task::JoinHandle<()>)>);

impl Drop for LiveProbes {
    fn drop(&mut self) {
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        for (key, tx, task) in &self.0 {
            if active.get(key).is_some_and(|current| current.same_channel(tx)) {
                active.remove(key);
            }
            task.abort();
        }
    }
}

impl LiveProbes {
    pub(crate) fn bind(profile: &Profile, mut lookup: impl FnMut(&str) -> Option<Rc<Proxy>>) -> Self {
        let mut bindings = Vec::new();
        for ob in &profile.outbounds {
            let Some(key) = route_key(profile, ob) else { continue };
            let Some(proxy) = lookup(&ob.tag) else { continue };
            let (tx, mut rx) = mpsc::channel::<Request>(8);
            let task = tokio::task::spawn_local(async move {
                while let Some(Request { url, warm, mut reply }) = rx.recv().await {
                    let check = async {
                        if warm { probe_twice(&proxy, &url).await.map(Some) } else { probe_once(&proxy, &url).await.map(|_| None) }
                    };
                    tokio::select! {
                        biased;
                        _ = reply.closed() => {}
                        res = check => { let _ = reply.send(res); }
                    }
                }
            });
            ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).insert(key, tx.clone());
            bindings.push((key, tx, task));
        }
        Self(bindings)
    }
}

pub(super) async fn check(profile: &Profile, ob: &Outbound, mode: Mode, url: &ProbeUrl) -> Option<ResultTime> {
    let key = route_key(profile, ob)?;
    let tx = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned()?;
    let (reply, result) = oneshot::channel();
    let closed = || Error::Io(std::io::ErrorKind::ConnectionAborted.into());
    if tx.send(Request { url: url.clone(), warm: mode == Mode::ProxyWarm, reply }).await.is_err() {
        return Some(Err(closed()));
    }
    Some(result.await.unwrap_or_else(|_| Err(closed())))
}
