use windows::{
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{HSTRING, Result as WinResult},
};

const APP_ID: &str = "com.numscope.helmr";

pub(super) fn deliver(title: &str, body: &str) -> Result<(), &'static str> {
    // Register only Helmr's per-user desktop identity. Never change the user's notification policy.
    let path = format!(r"Software\Classes\AppUserModelId\{APP_ID}");
    let key = windows_registry::CURRENT_USER
        .create(path)
        .map_err(|_| tr!("notification-register-failed"))?;
    if key.get_string("DisplayName").is_err() {
        key.set_string("DisplayName", "Helmr")
            .map_err(|_| tr!("notification-register-failed"))?;
    }

    // SAFETY: This dedicated worker pairs every successful initialization with one uninitialize.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| tr!("windows-notification-init"))?;
    let result = show(title, body);
    unsafe { RoUninitialize() };
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err(tr!("windows-notification-disabled")),
        Err(_) => Err(tr!("windows-notification-failed")),
    }
}

fn show(title: &str, body: &str) -> WinResult<bool> {
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?;
    if notifier.Setting()? != NotificationSetting::Enabled {
        return Ok(false);
    }
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(
        r#"<toast><visual><binding template="ToastGeneric"><text/><text/></binding></visual></toast>"#
    ))?;
    let fields = xml.GetElementsByTagName(&HSTRING::from("text"))?;
    fields.Item(0)?.SetInnerText(&HSTRING::from(title))?;
    fields.Item(1)?.SetInnerText(&HSTRING::from(body))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    notifier.Show(&toast)?;
    Ok(true)
}
