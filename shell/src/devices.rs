//! Devices a site may reach (WebHID, WebUSB, Web Serial), as the sites that set up a keyboard or a mouse do. CEF has
//! no chooser: it answers a page's ask with none. Ours (web.rs `DEVICE_SCRIPT`, ui/app.luau's bubble) lists what's
//! plugged in, and the one picked is let through for that site alone by Chromium's own policy, which its
//! `getDevices()` then hands the page. What was let through is the setting `device_sites`: space-separated
//! `api|origin|vid:pid|name`.

use std::sync::Mutex;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*, Properties::*, Usb::GUID_DEVINTERFACE_USB_DEVICE};
use windows::Win32::Foundation::{DEVPROPKEY, HANDLE};
use windows::Win32::System::Ioctl::GUID_DEVINTERFACE_COMPORT;

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub vid: u16,
    pub pid: u16,
    pub name: String,
    /// A HID collection's usage page and usage; 0 for the rest.
    usage: (u16, u16),
}

/// What a page asks for: `api` (hid, usb, serial), its `filters`, and those it leaves out (`not`).
pub struct Ask {
    pub id: String,
    /// The frame that asks, by CEF's identifier.
    pub frame: String,
    pub api: String,
    filters: Vec<serde_json::Value>,
    not: Vec<serde_json::Value>,
}

impl Ask {
    pub fn parse(json: &str) -> Option<Ask> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        let api = v["api"].as_str().filter(|a| ["hid", "usb", "serial"].contains(a))?;
        Some(Ask { id: v["id"].as_str()?.into(), frame: v["frame"].as_str().unwrap_or_default().into(), api: api.into(), filters: list("filters"), not: list("not") })
    }

    fn wants(&self, d: &Device) -> bool {
        let fits = |f: &serde_json::Value| {
            let is = |keys: [&str; 2], have: u16| keys.iter().all(|k| f[k].as_u64().is_none_or(|n| n == have as u64));
            is(["vendorId", "usbVendorId"], d.vid) && is(["productId", "usbProductId"], d.pid)
                && is(["usagePage", "usagePage"], d.usage.0) && is(["usage", "usage"], d.usage.1)
        };
        (self.filters.is_empty() || self.filters.iter().any(fits)) && !self.not.iter().any(fits)
    }

    /// The devices plugged in that fit, each once.
    pub fn devices(&self) -> Vec<Device> {
        let mut out: Vec<Device> = vec![];
        for d in plugged(&self.api) {
            if self.wants(&d) && !out.iter().any(|o| (o.vid, o.pid) == (d.vid, d.pid)) {
                out.push(d);
            }
        }
        out
    }
}

fn plugged(api: &str) -> Vec<Device> {
    let class = match api {
        "hid" => GUID_DEVINTERFACE_HID,
        "usb" => GUID_DEVINTERFACE_USB_DEVICE,
        _ => GUID_DEVINTERFACE_COMPORT,
    };
    let found = interfaces(&class).into_iter().filter_map(|path| {
        if api == "hid" {
            return hid(&path);
        }
        // shortcut: a serial port that isn't USB (COM1) has no ids to be let through by, so it isn't listed.
        let (vid, pid) = ids(&path)?;
        let keys = if api == "usb" { [DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_FriendlyName] } else { [DEVPKEY_Device_FriendlyName, DEVPKEY_Device_BusReportedDeviceDesc] };
        Some(Device { vid, pid, name: keys.iter().find_map(|k| property(&path, k)).unwrap_or_default(), usage: (0, 0) })
    });
    found.map(|mut d| {
        if d.name.trim().is_empty() {
            d.name = format!("{:04X}:{:04X}", d.vid, d.pid);
        }
        d
    }).collect()
}

/// The paths of a class's interfaces that are plugged in.
fn interfaces(class: &GUID) -> Vec<String> {
    let mut len = 0;
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut len, class, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(class, PCWSTR::null(), &mut buf, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// The USB ids in an interface's path (`\\?\usb#vid_1d57&pid_fa60#…`).
fn ids(path: &str) -> Option<(u16, u16)> {
    let path = path.to_ascii_lowercase();
    let id = |k: &str| path.split_once(k).and_then(|(_, r)| u16::from_str_radix(r.get(..4)?, 16).ok());
    Some((id("vid_")?, id("pid_")?))
}

/// A text property of the device behind an interface's path.
fn property(path: &str, key: &DEVPROPKEY) -> Option<String> {
    let instance = path.strip_prefix(r"\\?\")?.rsplit_once('#')?.0.replace('#', "\\");
    let wide: Vec<u16> = instance.encode_utf16().chain([0]).collect();
    let (mut node, mut kind, mut buf) = (0, DEVPROPTYPE::default(), [0u16; 256]);
    let mut size = std::mem::size_of_val(&buf) as u32;
    unsafe {
        if CM_Locate_DevNodeW(&mut node, PCWSTR(wide.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS
            || CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(buf.as_mut_ptr().cast()), &mut size, 0) != CR_SUCCESS
            || kind != DEVPROP_TYPE_STRING
        {
            return None;
        }
    }
    Some(text(&buf)).filter(|s| !s.is_empty())
}

fn text(buf: &[u16]) -> String { String::from_utf16_lossy(buf.split(|c| *c == 0).next().unwrap_or_default()).trim().to_string() }

/// A HID collection, unless it's one Chromium keeps from pages: a keyboard's or mouse's input, a security key.
fn hid(path: &str) -> Option<Device> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    // No access asked: its ids and names are read even while Windows holds it.
    let file = std::fs::OpenOptions::new().access_mode(0).share_mode(3).open(path).ok()?;
    let handle = HANDLE(file.as_raw_handle());
    let mut ids = HIDD_ATTRIBUTES { Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
    let (mut data, mut caps, mut name) = (PHIDP_PREPARSED_DATA::default(), HIDP_CAPS::default(), [0u16; 127]);
    unsafe {
        if !HidD_GetAttributes(handle, &mut ids) || !HidD_GetPreparsedData(handle, &mut data) {
            return None;
        }
        let read = HidP_GetCaps(data, &mut caps);
        let _ = HidD_FreePreparsedData(data);
        if read != HIDP_STATUS_SUCCESS {
            return None;
        }
        let _ = HidD_GetProductString(handle, name.as_mut_ptr().cast(), std::mem::size_of_val(&name) as u32);
    }
    let usage = (caps.UsagePage, caps.Usage);
    if matches!(usage, (1, 1 | 2 | 6 | 7) | (0xF1D0, _)) {
        return None;
    }
    Some(Device { vid: ids.VendorID, pid: ids.ProductID, name: text(&name), usage })
}

/// What a private window's sites were let reach: kept nowhere else.
static PRIVATE: Mutex<String> = Mutex::new(String::new());

pub fn forget_private() { PRIVATE.lock().unwrap().clear() }

/// shortcut: Chromium keeps these for the whole browser, so while a private window is open it and the normal ones
/// reach what the others' sites were let; split them if Chromium ever keeps them by profile.
fn allowed() -> String {
    let saved = if crate::store::all_private() { String::new() } else { crate::zgx_host::setting("device_sites") };
    format!("{saved} {}", PRIVATE.lock().unwrap()).trim().to_string()
}

/// Lets `origin` reach `d`. The list to save in `device_sites`, or none in a private window.
pub fn allow(origin: &str, api: &str, d: &Device) -> Option<String> {
    if crate::store::private() {
        let mut kept = PRIVATE.lock().unwrap();
        *kept = with(&kept, origin, api, d);
        return None;
    }
    Some(with(&crate::zgx_host::setting("device_sites"), origin, api, d))
}

fn with(list: &str, origin: &str, api: &str, d: &Device) -> String {
    let key = format!("{api}|{origin}|{:04x}:{:04x}|", d.vid, d.pid);
    let name: String = d.name.chars().map(|c| if c.is_whitespace() || c.is_control() || c == '|' { '_' } else { c }).collect();
    let mut all: Vec<String> = list.split(' ').filter(|e| !e.is_empty() && !e.starts_with(&key)).map(str::to_string).collect();
    all.push(format!("{key}{name}"));
    all.join(" ")
}

/// `list`'s devices for `api`, as Chromium's policy has them.
fn policy(list: &str, api: &str) -> serde_json::Value {
    list.split(' ').filter_map(|e| {
        let mut parts = e.split('|');
        let (a, origin, id) = (parts.next()?, parts.next()?, parts.next()?);
        let (vid, pid) = id.split_once(':')?;
        let (vid, pid) = (u16::from_str_radix(vid, 16).ok()?, u16::from_str_radix(pid, 16).ok()?);
        (a == api).then(|| serde_json::json!({"devices": [{"vendor_id": vid, "product_id": pid}], "urls": [origin]}))
    }).collect()
}

/// Tells Chromium what sites may reach. On CEF's UI thread.
pub fn apply() {
    use cef::ImplPreferenceManager;
    let list = allowed();
    let set = |prefs: &dyn Fn(&cef::CefString, &mut cef::Value, &mut cef::CefString) -> i32, key: &str, api: &str| {
        let json = policy(&list, api).to_string();
        let Some(mut value) = cef::parse_json(Some(&json.as_str().into()), cef::JsonParserOptions::default()) else { return };
        // Not empty: an empty string goes as a null pointer, and CEF then refuses the call.
        let mut error = cef::CefString::from("refused");
        if prefs(&key.into(), &mut value, &mut error) == 0 {
            eprintln!("devices: {key}: {error}");
        }
    };
    if let Some(p) = cef::preference_manager_get_global() {
        let all = |k: &cef::CefString, v: &mut cef::Value, e: &mut cef::CefString| p.set_preference(Some(k), Some(v), Some(e));
        set(&all, "managed.web_hid_allow_devices_for_urls", "hid");
        set(&all, "managed.serial_allow_usb_devices_for_urls", "serial");
    }
    for p in [crate::web::context(false), crate::web::context(true)].into_iter().flatten() {
        let own = |k: &cef::CefString, v: &mut cef::Value, e: &mut cef::CefString| p.set_preference(Some(k), Some(v), Some(e));
        set(&own, "profile.managed_web_usb_allow_devices_for_urls", "usb");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(usage: (u16, u16)) -> Device { Device { vid: 0x1d57, pid: 0xfa60, name: "2.4G Wireless|Device".into(), usage } }

    #[test]
    fn filters_as_the_page_asks() {
        let ask = |filters: &str, not: &str| Ask::parse(&format!(r#"{{"id":"a","api":"hid","filters":{filters},"not":{not}}}"#)).unwrap();
        let d = device((0xff00, 1));
        assert!(ask("[]", "[]").wants(&d));
        assert!(ask(r#"[{"vendorId":1},{"vendorId":7511,"usagePage":65280}]"#, "[]").wants(&d));
        assert!(!ask(r#"[{"vendorId":7511,"productId":1}]"#, "[]").wants(&d));
        assert!(!ask("[]", r#"[{"vendorId":7511}]"#).wants(&d));
        assert!(ask(r#"[{"usbVendorId":7511}]"#, "[]").wants(&d));
        assert!(Ask::parse(r#"{"id":"a","api":"midi"}"#).is_none());
    }

    #[test]
    fn a_site_gets_the_device_once() {
        let once = with("", "https://a.com", "hid", &device((0, 0)));
        assert_eq!(once, "hid|https://a.com|1d57:fa60|2.4G_Wireless_Device");
        assert_eq!(with(&once, "https://a.com", "hid", &device((0, 0))), once);
        assert_eq!(policy(&once, "hid").to_string(), r#"[{"devices":[{"product_id":64096,"vendor_id":7511}],"urls":["https://a.com"]}]"#);
        assert_eq!(policy(&once, "usb").to_string(), "[]");
        assert_eq!(policy("junk a|b", "a").to_string(), "[]");
    }

    #[test]
    fn ids_come_from_the_path() {
        assert_eq!(ids(r"\\?\usb#vid_1d57&pid_fa60#7&c8#{a5dcbf10}"), Some((0x1d57, 0xfa60)));
        assert_eq!(ids(r"\\?\acpi#pnp0501#0#{86e0d1e0}"), None);
    }

    /// `cargo test devices_here -- --ignored --nocapture`: what each chooser would list on this computer.
    #[test]
    #[ignore]
    fn devices_here() {
        for api in ["hid", "usb", "serial"] {
            println!("{api}: {:#?}", Ask { id: String::new(), frame: String::new(), api: api.into(), filters: vec![], not: vec![] }.devices());
        }
    }
}
