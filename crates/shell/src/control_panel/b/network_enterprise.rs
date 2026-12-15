//! Profiles for new 802.1X connections, and their activation on the system bus.

use async_io::Timer;
use futures_lite::{StreamExt, future};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Proxy};

const NM: &str = "org.freedesktop.NetworkManager";
const MANAGER_PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const AP_8021X: u32 = 0x200;
const AP_SUITE_B: u32 = 0x2000;
const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(90);
const BUS_TIMEOUT: Duration = Duration::from_secs(30);

type Settings = HashMap<&'static str, HashMap<&'static str, Value<'static>>>;
type Options = HashMap<&'static str, Value<'static>>;
type Failure = &'static str;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Method {
    Peap,
    Ttls,
    Tls,
}

impl Method {
    pub(super) const CHOICES: [(Self, &'static str); 3] = [
        (Self::Peap, "PEAP"),
        (Self::Ttls, "TTLS"),
        (Self::Tls, "EAP-TLS"),
    ];

    pub(super) fn inner(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Peap => &[("mschapv2", "MSCHAPv2"), ("gtc", "GTC")],
            Self::Ttls => &[
                ("pap", "PAP"),
                ("mschapv2", "MSCHAPv2"),
                ("mschap", "MSCHAP"),
                ("chap", "CHAP"),
            ],
            Self::Tls => &[],
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Peap => "peap",
            Self::Ttls => "ttls",
            Self::Tls => "tls",
        }
    }
}

pub(super) enum Trust {
    System,
    File(String),
}

pub(super) enum Credentials {
    Password {
        inner: &'static str,
        anonymous: String,
        password: String,
    },
    Certificate {
        certificate: String,
        key: String,
        key_password: String,
    },
}

pub(super) struct Enterprise {
    pub(super) ssid: String,
    pub(super) hidden: bool,
    pub(super) method: Method,
    pub(super) identity: String,
    pub(super) domain: String,
    pub(super) trust: Trust,
    pub(super) credentials: Credentials,
}

fn file_reference(path: &str, error: Failure) -> Result<Value<'static>, Failure> {
    if !Path::new(path).is_absolute() || path.contains('\0') {
        return Err(error);
    }
    // NetworkManager's path scheme is a NUL-terminated byte array.
    Ok(Value::from(format!("file://{path}\0").into_bytes()))
}

fn server_domain(domain: &str) -> bool {
    let domain = domain.strip_suffix('.').unwrap_or(domain);
    domain.len() <= 253
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

impl Enterprise {
    fn settings(self) -> Result<Settings, Failure> {
        if self.ssid.is_empty() || self.ssid.len() > 32 {
            return Err("The network name must contain 1 to 32 bytes.");
        }
        let identity = self.identity.trim();
        if identity.is_empty() || identity.contains('\0') {
            return Err("Enter your sign-in identity.");
        }
        let domain = self.domain.trim();
        if !server_domain(domain) {
            return Err("Enter the server domain, such as radius.example.org.");
        }
        let mut eap = HashMap::from([
            ("eap", Value::from(vec![self.method.name()])),
            ("identity", Value::from(identity.to_owned())),
            (
                "domain-match",
                Value::from(domain.trim_end_matches('.').to_owned()),
            ),
        ]);
        match self.trust {
            Trust::System => {
                eap.insert("system-ca-certs", Value::from(true));
            }
            Trust::File(path) => {
                eap.insert(
                    "ca-cert",
                    file_reference(&path, "Enter an absolute path for the CA certificate.")?,
                );
            }
        }
        match self.credentials {
            Credentials::Password {
                inner,
                anonymous,
                password,
            } if self.method.inner().iter().any(|(name, _)| *name == inner) => {
                if password.is_empty() || password.contains('\0') {
                    return Err("Enter your sign-in password.");
                }
                let anonymous = anonymous.trim();
                if anonymous.contains('\0') {
                    return Err("Enter a valid anonymous identity.");
                }
                if !anonymous.is_empty() {
                    eap.insert("anonymous-identity", Value::from(anonymous.to_owned()));
                }
                eap.insert("phase2-auth", Value::from(inner));
                eap.insert("password", Value::from(password));
            }
            Credentials::Certificate {
                certificate,
                key,
                key_password,
            } if self.method == Method::Tls => {
                eap.insert(
                    "client-cert",
                    file_reference(
                        &certificate,
                        "Enter an absolute path for the client certificate.",
                    )?,
                );
                eap.insert(
                    "private-key",
                    file_reference(&key, "Enter an absolute path for the client private key.")?,
                );
                if key_password.contains('\0') {
                    return Err("Enter a valid private key password.");
                }
                if !key_password.is_empty() {
                    eap.insert("private-key-password", Value::from(key_password));
                }
            }
            _ => return Err("Select an inner authentication method compatible with EAP."),
        }
        Ok(HashMap::from([
            (
                "connection",
                HashMap::from([
                    ("id", Value::from(self.ssid.clone())),
                    ("type", Value::from("802-11-wireless")),
                ]),
            ),
            (
                "802-11-wireless",
                HashMap::from([
                    ("ssid", Value::from(self.ssid.into_bytes())),
                    ("mode", Value::from("infrastructure")),
                    ("hidden", Value::from(self.hidden)),
                ]),
            ),
            (
                "802-11-wireless-security",
                HashMap::from([("key-mgmt", Value::from("wpa-eap"))]),
            ),
            ("802-1x", eap),
        ]))
    }
}

async fn proxy<'a>(
    bus: &Connection,
    path: &'a str,
    interface: &'static str,
) -> zbus::Result<Proxy<'a>> {
    Proxy::new(bus, NM, path, interface).await
}

async fn select_device(
    bus: &Connection,
    manager: &Proxy<'_>,
    ssid: &str,
    hidden: bool,
) -> Result<(OwnedObjectPath, OwnedObjectPath, bool), Failure> {
    let devices: Vec<OwnedObjectPath> = manager
        .call("GetDevices", &())
        .await
        .map_err(|_| "NetworkManager cannot list the network adapters.")?;
    for device in devices {
        let Ok(device_proxy) = proxy(bus, device.as_str(), DEVICE).await else {
            continue;
        };
        if device_proxy.get_property::<u32>("DeviceType").await.ok() != Some(2) {
            continue;
        }
        if hidden {
            return Ok((device, OwnedObjectPath::try_from("/").unwrap(), false));
        }
        let Ok(wireless) = proxy(bus, device.as_str(), WIRELESS).await else {
            continue;
        };
        let Ok(points): Result<Vec<OwnedObjectPath>, _> =
            wireless.call("GetAccessPoints", &()).await
        else {
            continue;
        };
        for point in points {
            let Ok(ap) = proxy(bus, point.as_str(), ACCESS_POINT).await else {
                continue;
            };
            if !ap
                .get_property::<Vec<u8>>("Ssid")
                .await
                .is_ok_and(|bytes| ssid.as_bytes() == bytes)
            {
                continue;
            }
            let wpa = ap.get_property::<u32>("WpaFlags").await.unwrap_or_default();
            let rsn = ap.get_property::<u32>("RsnFlags").await.unwrap_or_default();
            if (wpa | rsn) & AP_8021X != 0 {
                return Ok((device, point, false));
            }
            if rsn & AP_SUITE_B != 0 {
                return Ok((device, point, true));
            }
        }
    }
    Err(if hidden {
        "No Wi-Fi adapter is available."
    } else {
        "The enterprise network is no longer in range."
    })
}

fn activation_state(state: u32) -> Result<bool, Failure> {
    match state {
        1 => Ok(false),
        2 => Ok(true),
        _ => Err("Wi-Fi sign-in failed. Check the credentials and certificate settings."),
    }
}

async fn wait_for_activation(bus: &Connection, path: &OwnedObjectPath) -> Result<(), Failure> {
    const LOST: Failure = "NetworkManager lost the Wi-Fi connection before sign-in completed.";
    let active = proxy(bus, path.as_str(), ACTIVE).await.map_err(|_| LOST)?;
    let mut changes = active.receive_property_changed::<u32>("State").await;
    if activation_state(
        active
            .get_property::<u32>("State")
            .await
            .map_err(|_| LOST)?,
    )? {
        return Ok(());
    }
    while let Some(state) = changes.next().await {
        if activation_state(state.get().await.map_err(|_| LOST)?)? {
            return Ok(());
        }
    }
    Err(LOST)
}

async fn activate(
    ssid: String,
    hidden: bool,
    method: Method,
    mut settings: Settings,
) -> Result<(), Failure> {
    let unavailable = "Cannot reach NetworkManager on the system bus.";
    let builder = zbus::connection::Builder::system().map_err(|_| unavailable)?;
    let bus = builder
        .method_timeout(BUS_TIMEOUT)
        .build()
        .await
        .map_err(|_| unavailable)?;
    let manager = proxy(&bus, MANAGER_PATH, NM)
        .await
        .map_err(|_| "Cannot reach NetworkManager.")?;
    let (device, ap, suite_b) = select_device(&bus, &manager, &ssid, hidden).await?;
    if suite_b {
        if method != Method::Tls {
            return Err("This network requires EAP-TLS.");
        }
        settings
            .get_mut("802-11-wireless-security")
            .unwrap()
            .insert("key-mgmt", Value::from("wpa-eap-suite-b-192"));
    }
    // Save only after activation succeeds, so a failed attempt leaves no saved profile.
    let options = Options::from([("persist", Value::from("volatile"))]);
    let (profile, active, _): (
        OwnedObjectPath,
        OwnedObjectPath,
        HashMap<String, OwnedValue>,
    ) = manager
        .call(
            "AddAndActivateConnection2",
            &(settings, device, ap, options),
        )
        .await
        .map_err(|_| "NetworkManager rejected the Wi-Fi profile or the activation request.")?;
    let activation = future::race(wait_for_activation(&bus, &active), async {
        Timer::after(ACTIVATION_TIMEOUT).await;
        Err("Wi-Fi sign-in timed out.")
    })
    .await;
    if let Err(error) = activation {
        let _ = manager
            .call::<_, _, ()>("DeactivateConnection", &(&active,))
            .await;
        return Err(error);
    }
    let saved = proxy(&bus, profile.as_str(), PROFILE).await;
    let error = "Wi-Fi connected, but NetworkManager could not save the profile.";
    let _: HashMap<String, OwnedValue> = saved
        .map_err(|_| error)?
        .call("Update2", &(Settings::new(), 1u32, Options::new()))
        .await
        .map_err(|_| error)?;
    Ok(())
}

/// Run on a worker. D-Bus errors may include input values, so return static messages.
pub(super) fn connect(profile: Enterprise) -> Result<(), Failure> {
    let ssid = profile.ssid.clone();
    let hidden = profile.hidden;
    let method = profile.method;
    let settings = profile.settings()?;
    async_io::block_on(activate(ssid, hidden, method, settings))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn password_profile(method: Method, inner: &'static str) -> Enterprise {
        Enterprise {
            ssid: "Campus Wi-Fi".into(),
            hidden: false,
            method,
            identity: "student".into(),
            domain: "radius.example.org".into(),
            trust: Trust::System,
            credentials: Credentials::Password {
                inner,
                anonymous: "anonymous@example.org".into(),
                password: " test password ".into(),
            },
        }
    }

    #[test]
    fn peap_and_ttls_keep_only_the_selected_inner_method() {
        for (method, inner) in [(Method::Peap, "mschapv2"), (Method::Ttls, "pap")] {
            let profile = password_profile(method, inner).settings().unwrap();
            let eap = &profile["802-1x"];
            assert_eq!(eap["eap"], Value::from(vec![method.name()]));
            assert_eq!(eap["phase2-auth"], Value::from(inner));
            assert!(!eap.contains_key("phase2-autheap"));
            assert_eq!(eap["identity"], Value::from("student"));
            assert_eq!(
                eap["anonymous-identity"],
                Value::from("anonymous@example.org")
            );
            assert_eq!(eap["password"], Value::from(" test password "));
            assert_eq!(eap["system-ca-certs"], Value::from(true));
            assert_eq!(eap["domain-match"], Value::from("radius.example.org"));
            assert!(!eap.contains_key("ca-cert"));
            assert!(!eap.contains_key("private-key"));
            assert_eq!(profile["802-11-wireless"]["hidden"], Value::from(false));
            assert_eq!(
                profile["802-11-wireless-security"]["key-mgmt"],
                Value::from("wpa-eap")
            );
        }
    }

    #[test]
    fn hidden_tls_uses_certificate_paths_and_no_inner_authentication() {
        let profile = Enterprise {
            hidden: true,
            trust: Trust::File("/etc/wifi/campus CA.pem".into()),
            credentials: Credentials::Certificate {
                certificate: "/etc/wifi/user.pem".into(),
                key: "/etc/wifi/user.key".into(),
                key_password: "test passphrase".into(),
            },
            ..password_profile(Method::Tls, "")
        }
        .settings()
        .unwrap();
        let eap = &profile["802-1x"];
        assert_eq!(eap["eap"], Value::from(vec!["tls"]));
        for (field, path) in [
            ("ca-cert", "file:///etc/wifi/campus CA.pem\0"),
            ("client-cert", "file:///etc/wifi/user.pem\0"),
            ("private-key", "file:///etc/wifi/user.key\0"),
        ] {
            assert_eq!(eap[field], Value::from(path.as_bytes().to_vec()));
        }
        assert_eq!(eap["private-key-password"], Value::from("test passphrase"));
        assert!(!eap.contains_key("system-ca-certs"));
        assert!(!eap.contains_key("phase2-auth"));
        assert!(!eap.contains_key("password"));
        assert_eq!(profile["802-11-wireless"]["hidden"], Value::from(true));
    }

    #[test]
    fn rejects_invalid_credentials_and_unverified_server_profiles() {
        let mut profile = password_profile(Method::Peap, "pap");
        assert!(profile.settings().is_err());
        profile = password_profile(Method::Ttls, "pap");
        profile.domain = "*.example.org;other.org".into();
        assert!(profile.settings().is_err());
        profile = password_profile(Method::Peap, "mschapv2");
        profile.trust = Trust::File("campus-ca.pem".into());
        assert!(profile.settings().is_err());
        profile = password_profile(Method::Peap, "mschapv2");
        profile.identity = " ".into();
        assert!(profile.settings().is_err());
        profile = password_profile(Method::Peap, "mschapv2");
        profile.ssid = "é".repeat(17);
        assert!(profile.settings().is_err());
        profile = password_profile(Method::Peap, "mschapv2");
        if let Credentials::Password { password, .. } = &mut profile.credentials {
            password.clear();
        }
        assert!(profile.settings().is_err());
    }

    #[test]
    fn accepted_request_is_pending_until_the_connection_is_activated() {
        assert_eq!(activation_state(1), Ok(false));
        assert_eq!(activation_state(2), Ok(true));
        for state in [0, 3, 4] {
            assert!(activation_state(state).is_err());
        }
    }
}
