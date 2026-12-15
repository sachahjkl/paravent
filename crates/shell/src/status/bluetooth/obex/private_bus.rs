use super::*;

const SESSION: &str = "/org/bluez/obex/session1";
const FILE: &str = "/org/bluez/obex/session1/transfer1";
struct Manager(Sender<String>);
#[zbus::interface(name = "org.bluez.obex.AgentManager1")]
impl Manager {
    fn register_agent(&self, path: OwnedObjectPath, #[zbus(header)] header: Header<'_>) {
        assert_eq!(path.as_str(), AGENT);
        self.0
            .try_send(header.sender().unwrap().to_string())
            .unwrap();
    }
    fn unregister_agent(&self, path: OwnedObjectPath) {
        assert_eq!(path.as_str(), AGENT);
    }
}
struct Session;
#[zbus::interface(name = "org.bluez.obex.Session1")]
impl Session {
    #[zbus(property)]
    fn destination(&self) -> &str {
        "01:02:03:04:05:06"
    }
}
struct Transfer;
#[zbus::interface(name = "org.bluez.obex.Transfer1")]
impl Transfer {
    #[zbus(property)]
    fn name(&self) -> &str {
        "test.txt"
    }
    #[zbus(property)]
    fn session(&self) -> ObjectPath<'static> {
        ObjectPath::try_from(SESSION).unwrap()
    }
    #[zbus(property)]
    fn size(&self) -> u64 {
        123
    }
}
struct Client;
#[zbus::interface(name = "org.bluez.obex.Client1")]
impl Client {
    fn create_session(
        &self,
        peer: String,
        args: HashMap<String, OwnedValue>,
    ) -> ObjectPath<'static> {
        assert_eq!(peer, "01:02:03:04:05:06");
        assert_eq!(<&str>::try_from(&args["Target"]).unwrap(), "opp");
        ObjectPath::try_from(SESSION).unwrap()
    }
    fn remove_session(&self, path: OwnedObjectPath) {
        assert_eq!(path.as_str(), SESSION);
    }
}
struct Push;
#[zbus::interface(name = "org.bluez.obex.ObjectPush1")]
impl Push {
    async fn send_file(
        &self,
        file: String,
        #[zbus(connection)] bus: &Connection,
    ) -> (ObjectPath<'static>, HashMap<String, OwnedValue>) {
        assert!(file.ends_with("test.txt"));
        let props = HashMap::from([("Status", Value::from("complete"))]);
        bus.emit_signal(
            None::<&str>,
            FILE,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &(TRANSFER, props, Vec::<String>::new()),
        )
        .await
        .unwrap();
        (ObjectPath::try_from(FILE).unwrap(), HashMap::new())
    }
}

#[test]
#[ignore = "Run only under dbus-run-session with a private bus"]
fn file_exchange() {
    assert_eq!(std::env::var("PARAVENT_TEST_OBEX").as_deref(), Ok("1"));
    future::block_on(future::race(round_trip(), async {
        async_io::Timer::after(Duration::from_secs(8)).await;
        panic!("OBEX service did not finish")
    }));
}

async fn round_trip() {
    let (register, registered) = async_channel::bounded(1);
    let bus = zbus::connection::Builder::session()
        .unwrap()
        .serve_at(ROOT, Manager(register))
        .unwrap()
        .serve_at(ROOT, Client)
        .unwrap()
        .serve_at(SESSION, Session)
        .unwrap()
        .serve_at(SESSION, Push)
        .unwrap()
        .serve_at(FILE, Transfer)
        .unwrap()
        .name(SERVICE)
        .unwrap()
        .build()
        .await
        .unwrap();
    let folder = std::env::temp_dir().join(format!("obex-private-{}", std::process::id()));
    let (stop, rx) = async_channel::bounded(1);
    let (events, notices) = async_channel::unbounded();
    let receiver = receive(folder.clone(), rx, move |event| {
        events.try_send(event).unwrap()
    });
    let exercise = async {
        let owner = registered.recv().await.unwrap();
        let proxy = Proxy::new(&bus, owner.as_str(), AGENT, "org.bluez.obex.Agent1")
            .await
            .unwrap();
        assert!(matches!(notices.recv().await.unwrap(), Event::Ready));
        let path = ObjectPath::try_from(FILE).unwrap();
        for accept in [false, true] {
            let answer = async {
                let Event::Ask {
                    name,
                    peer,
                    size,
                    answer,
                } = notices.recv().await.unwrap()
                else {
                    panic!("no prompt")
                };
                assert_eq!(name, "test.txt");
                assert_eq!(size, Some(123));
                assert_eq!(peer, "01:02:03:04:05:06");
                answer.try_send(accept).unwrap();
            };
            let (result, ()) =
                future::zip(proxy.call::<_, _, String>("AuthorizePush", &path), answer).await;
            assert!(matches!(notices.recv().await.unwrap(), Event::Close));
            if accept {
                let file = result.unwrap();
                assert!(Path::new(&file).starts_with(&folder));
                std::fs::write(&file, b"test").unwrap();
                send("00:01:02:03:04:05", "01:02:03:04:05:06", &file)
                    .await
                    .unwrap();
            } else {
                assert!(result.is_err());
                assert!(!folder.exists());
            }
        }
        stop.close();
    };
    let (result, ()) = future::zip(receiver, exercise).await;
    result.unwrap();
    std::fs::remove_dir_all(folder).unwrap();
}
