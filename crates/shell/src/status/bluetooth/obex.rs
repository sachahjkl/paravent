use async_channel::{Receiver, Sender};
use futures_lite::{StreamExt, future};
use std::collections::HashMap;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use zbus::{
    Connection, Proxy,
    message::Header,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

const SERVICE: &str = "org.bluez.obex";
const ROOT: &str = "/org/bluez/obex";
const AGENT: &str = "/org/paravent/FileReceiver";
const TRANSFER: &str = "org.bluez.obex.Transfer1";

pub(super) enum Event {
    Ready,
    Ask {
        name: String,
        peer: String,
        size: Option<u64>,
        answer: Sender<bool>,
    },
    Close,
}

struct Agent {
    owner: String,
    notify: Box<dyn Fn(Event) + Send + Sync>,
    pending: Mutex<Option<Sender<bool>>>,
    folder: PathBuf,
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.contains(['/', '\\'])
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

fn destination(folder: &Path, name: &str) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind};
    if !safe_name(name) || !folder.is_absolute() {
        return Err(ErrorKind::InvalidInput.into());
    }
    std::fs::create_dir_all(folder)?;
    for index in 1..=10000 {
        let dir = folder.join(format!("Bluetooth {index}"));
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {
                return dir
                    .join(name)
                    .into_os_string()
                    .into_string()
                    .map_err(|_| ErrorKind::InvalidData.into());
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(Error::other("Too many Bluetooth folders."))
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.obex.Error")]
enum Refusal {
    Rejected(String),
}

impl Agent {
    fn authorized(&self, header: &Header<'_>) -> bool {
        header.sender().is_some_and(|s| s.as_str() == self.owner)
    }
    fn cancel_pending(&self) {
        if let Some(tx) = self.pending.lock().unwrap().as_ref() {
            tx.close();
        }
    }
}

#[zbus::interface(name = "org.bluez.obex.Agent1")]
impl Agent {
    async fn authorize_push(
        &self,
        transfer: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<String, Refusal> {
        let reject = || Refusal::Rejected("File not accepted".into());
        if !self.authorized(&header) {
            return Err(reject());
        }
        let (tx, rx) = async_channel::bounded(1);
        {
            let mut slot = self.pending.lock().unwrap();
            if slot.is_some() {
                return Err(reject());
            }
            *slot = Some(tx.clone());
        }
        let ask = async {
            let proxy = Proxy::new(bus, self.owner.as_str(), transfer.as_str(), TRANSFER)
                .await
                .ok()?;
            let name: String = proxy.get_property("Name").await.ok()?;
            if !safe_name(&name) {
                return None;
            }
            let session: OwnedObjectPath = proxy.get_property("Session").await.ok()?;
            let peer: String = Proxy::new(
                bus,
                self.owner.as_str(),
                session.as_str(),
                "org.bluez.obex.Session1",
            )
            .await
            .ok()?
            .get_property("Destination")
            .await
            .ok()?;
            let size = proxy.get_property("Size").await.ok();
            if tx.is_closed() {
                return None;
            }
            (self.notify)(Event::Ask {
                name: name.clone(),
                peer,
                size,
                answer: tx.clone(),
            });
            if rx.recv().await.ok()? && !tx.is_closed() {
                Some(name)
            } else {
                None
            }
        };
        let name = future::race(ask, async {
            async_io::Timer::after(Duration::from_secs(25)).await;
            None
        })
        .await;
        (self.notify)(Event::Close);
        self.pending.lock().unwrap().take();
        destination(&self.folder, &name.ok_or_else(reject)?)
            .map_err(|e| Refusal::Rejected(e.to_string()))
    }

    fn cancel(&self, #[zbus(header)] header: Header<'_>) {
        if self.authorized(&header) {
            self.cancel_pending();
        }
    }
    fn release(&self, #[zbus(header)] header: Header<'_>) {
        if self.authorized(&header) {
            self.cancel_pending();
        }
    }
}

pub(super) async fn receive(
    folder: PathBuf,
    stop: Receiver<()>,
    notify: impl Fn(Event) + Send + Sync + 'static,
) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await?;
    let name = zbus::names::WellKnownName::try_from(SERVICE)?;
    if !dbus.name_has_owner(name.clone().into()).await? {
        dbus.start_service_by_name(name.clone(), 0).await?;
    }
    let mut changes = dbus
        .receive_name_owner_changed_with_args(&[(0, SERVICE)])
        .await?;
    let owner = dbus.get_name_owner(name.into()).await?.to_string();
    let manager = Proxy::new(&bus, owner.as_str(), ROOT, "org.bluez.obex.AgentManager1").await?;
    let notify = std::sync::Arc::new(notify);
    let events = notify.clone();
    bus.object_server()
        .at(
            AGENT,
            Agent {
                owner: owner.clone(),
                pending: Mutex::default(),
                folder,
                notify: Box::new(move |e| events(e)),
            },
        )
        .await?;
    let path = ObjectPath::try_from(AGENT)?;
    manager.call::<_, _, ()>("RegisterAgent", &path).await?;
    notify(Event::Ready);
    if future::race(
        async {
            let _ = stop.recv().await;
            true
        },
        async {
            changes.next().await;
            false
        },
    )
    .await
    {
        let _ = manager.call::<_, _, ()>("UnregisterAgent", &path).await;
        Ok(())
    } else {
        Err(zbus::Error::Failure(
            "Bluetooth file service stopped.".into(),
        ))
    }
}

pub(super) async fn send(source: &str, peer: &str, file: &str) -> zbus::Result<()> {
    if !std::fs::symlink_metadata(file).is_ok_and(|m| m.is_file()) {
        return Err(zbus::Error::Failure("Select a regular file.".into()));
    }
    let bus = Connection::session().await?;
    let client = Proxy::new(&bus, SERVICE, ROOT, "org.bluez.obex.Client1").await?;
    let args = HashMap::from([
        ("Target", Value::from("opp")),
        ("Source", Value::from(source)),
    ]);
    let session: OwnedObjectPath = client.call("CreateSession", &(peer, args)).await?;
    let result = async {
        let push = Proxy::new(
            &bus,
            SERVICE,
            session.as_str(),
            "org.bluez.obex.ObjectPush1",
        )
        .await?;
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(SERVICE)?
            .interface("org.freedesktop.DBus.Properties")?
            .member("PropertiesChanged")?
            .path_namespace(session.as_str())?
            .build();
        let mut events = zbus::MessageStream::for_match_rule(rule, &bus, Some(128)).await?;
        let (path, mut props): (OwnedObjectPath, HashMap<String, OwnedValue>) =
            push.call("SendFile", &file).await?;
        loop {
            if let Some(value) = props.get("Status").and_then(|v| <&str>::try_from(v).ok()) {
                match value {
                    "complete" => return Ok(()),
                    "error" => return Err(zbus::Error::Failure("The transfer failed.".into())),
                    _ => {}
                }
            }
            let msg = events
                .next()
                .await
                .ok_or_else(|| zbus::Error::Failure("Bluetooth disconnected.".into()))??;
            if msg
                .header()
                .path()
                .is_some_and(|p| p.as_str() == path.as_str())
            {
                let (interface, changed, _): (String, HashMap<String, OwnedValue>, Vec<String>) =
                    msg.body().deserialize()?;
                if interface == TRANSFER {
                    props = changed;
                }
            }
        }
    };
    let outcome = future::race(result, async {
        async_io::Timer::after(Duration::from_secs(1800)).await;
        Err(zbus::Error::Failure("Transfer timed out.".into()))
    })
    .await;
    let _ = client.call::<_, _, ()>("RemoveSession", &session).await;
    outcome
}

#[cfg(test)]
mod private_bus;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn received_files_do_not_escape_or_replace_each_other() {
        let folder = std::env::temp_dir().join(format!("obex-test-{}", std::process::id()));
        for name in [
            "",
            "..",
            ".hidden",
            "a/b",
            "a\\b",
            "/tmp/d",
            "a\nb",
            "a\u{202e}txt",
        ] {
            assert!(!safe_name(name));
        }
        let first = destination(&folder, "été.jpg").unwrap();
        std::fs::write(&first, b"original").unwrap();
        let second = destination(&folder, "été.jpg").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(first).unwrap(), b"original");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
