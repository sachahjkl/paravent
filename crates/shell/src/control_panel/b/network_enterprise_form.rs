use super::network::form_row;
use super::network_edit::{FIELD_WIDTH, LABEL_WIDTH, connect_controls, field, secret_field};
use crate::ui::cp_combo;
use anti_webui::prelude::*;
use std::rc::Rc;

#[path = "network_enterprise.rs"]
mod network_enterprise;
use network_enterprise::{Credentials, Enterprise, Method, Trust};

pub(super) fn enterprise_form(
    ssid: impl Fn() -> String + Clone + 'static,
    busy: Signal<bool>,
    cancel: Option<impl Fn() + 'static>,
    connected: impl Fn() + 'static,
) -> Div {
    let hidden = cancel.is_some();
    let authentication = signal(0usize);
    let phase_two = signal(0usize);
    let ca_source = signal(0usize);
    let identity = signal(String::new());
    let anonymous = signal(String::new());
    let domain = signal(String::new());
    let ca_file = signal(String::new());
    let certificate = signal(String::new());
    let private_key = signal(String::new());
    let password = signal(String::new());
    let key_password = signal(String::new());
    let password_visible = signal(false);
    let key_password_visible = signal(false);
    let failed = signal(String::new());
    let method = move || Method::CHOICES[authentication.get()].0;
    let connected = Rc::new(connected);
    let current_ssid = ssid.clone();
    effect(move || {
        let _ = authentication.get();
        let _ = current_ssid();
        phase_two.set(0);
        password.set(String::new());
        key_password.set(String::new());
        password_visible.set(false);
        key_password_visible.set(false);
        failed.set(String::new());
    });
    let join = move || {
        if busy.get_untracked() {
            return;
        }
        let method = untrack(method);
        let profile = Enterprise {
            ssid: untrack(&ssid),
            hidden,
            method,
            identity: identity.get_untracked(),
            domain: domain.get_untracked(),
            trust: if ca_source.get_untracked() == 0 {
                Trust::System
            } else {
                Trust::File(ca_file.get_untracked())
            },
            credentials: if method == Method::Tls {
                Credentials::Certificate {
                    certificate: certificate.get_untracked(),
                    key: private_key.get_untracked(),
                    key_password: key_password.get_untracked(),
                }
            } else {
                Credentials::Password {
                    inner: method.inner()[phase_two.get_untracked()].0,
                    anonymous: anonymous.get_untracked(),
                    password: password.get_untracked(),
                }
            },
        };
        failed.set(String::new());
        busy.set(true);
        let connected = connected.clone();
        crate::background::off_thread(
            move || network_enterprise::connect(profile),
            move |result| {
                if busy.is_alive() {
                    busy.set(false);
                    match result {
                        Ok(()) => {
                            password.set(String::new());
                            key_password.set(String::new());
                            password_visible.set(false);
                            key_password_visible.set(false);
                            connected();
                        }
                        Err(error) => failed.set(error.to_owned()),
                    }
                }
            },
        );
    };
    div()
        .flex()
        .flex_col()
        .gap(6.0_f32)
        .child(form_row(
            "EAP method:",
            LABEL_WIDTH,
            cp_combo(
                Method::CHOICES
                    .iter()
                    .map(|(_, label)| (*label).to_owned())
                    .collect(),
                authentication,
            )
            .w(FIELD_WIDTH)
            .disabled(move || busy.get()),
        ))
        .child(show(
            move || method() != Method::Tls,
            move || {
                form_row(
                    "Inner authentication:",
                    LABEL_WIDTH,
                    dyn_view(move || {
                        cp_combo(
                            method()
                                .inner()
                                .iter()
                                .map(|(_, label)| (*label).to_owned())
                                .collect(),
                            phase_two,
                        )
                        .w(FIELD_WIDTH)
                    }),
                )
            },
        ))
        .child(form_row("Identity:", LABEL_WIDTH, field(identity, "")))
        .child(show(
            move || method() != Method::Tls,
            move || {
                form_row(
                    "Anonymous identity:",
                    LABEL_WIDTH,
                    field(anonymous, "Optional"),
                )
            },
        ))
        .child(form_row(
            "Server domain:",
            LABEL_WIDTH,
            field(domain, "radius.example.org"),
        ))
        .child(form_row(
            "Trusted CA:",
            LABEL_WIDTH,
            cp_combo(
                vec!["System certificates".into(), "CA certificate file".into()],
                ca_source,
            )
            .w(FIELD_WIDTH),
        ))
        .child(show(
            move || ca_source.get() == 1,
            move || {
                form_row(
                    "CA certificate:",
                    LABEL_WIDTH,
                    field(ca_file, "/path/to/ca.pem"),
                )
            },
        ))
        .child(show(
            move || method() == Method::Tls,
            move || {
                div()
                    .flex()
                    .flex_col()
                    .gap(6.0_f32)
                    .child(form_row(
                        "Client certificate:",
                        LABEL_WIDTH,
                        field(certificate, "/path/to/client.pem"),
                    ))
                    .child(form_row(
                        "Private key:",
                        LABEL_WIDTH,
                        field(private_key, "/path/to/client.key"),
                    ))
                    .child(form_row(
                        "Private key password:",
                        LABEL_WIDTH,
                        secret_field(key_password, key_password_visible, "If encrypted"),
                    ))
            },
        ))
        .child(show(
            move || method() != Method::Tls,
            move || {
                form_row(
                    "Password:",
                    LABEL_WIDTH,
                    secret_field(password, password_visible, ""),
                )
            },
        ))
        .child(connect_controls(busy, failed, join, cancel))
}
