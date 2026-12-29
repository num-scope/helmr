use std::{collections::HashMap, time::Duration};
use zbus::{blocking::connection::Builder, zvariant::Value};

pub(super) fn deliver(title: &str, body: &str) -> Result<(), &'static str> {
    const SERVICE: &str = "org.freedesktop.Notifications";
    let bus = Builder::session()
        .and_then(|b| b.method_timeout(Duration::from_secs(5)).build())
        .map_err(|_| tr!("dbus-unavailable"))?;
    let body = body
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let actions: [&str; 0] = [];
    let hints = HashMap::<&str, Value>::new();
    bus.call_method(
        Some(SERVICE),
        "/org/freedesktop/Notifications",
        Some(SERVICE),
        "Notify",
        &(
            "Helmr",
            0u32,
            "helmr",
            title,
            body,
            actions.as_slice(),
            hints,
            -1i32,
        ),
    )
    .map(|_| ())
    .map_err(|_| tr!("notification-send-failed"))
}
