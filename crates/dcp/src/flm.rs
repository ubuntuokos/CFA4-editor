//! The SMPTE ST 430-16:2017 Extended Facility List Message (FLM-X), read from its XML: the
//! facility, its auditoriums, the suites of security devices (each with one security manager), the
//! non-security devices and their certificate chains. It is what an issuer of KDMs collects about
//! a theatre (ISDCF-08, CFA4-ST430-001). Nothing is written, and no certificate is validated here:
//! the thumbprints are the SHA-1 digest of each `X509Certificate`, as a KDM names its devices.

use roxmltree::Node;

use crate::{Limits, Uuid};

/// The namespace of an ST 430-16 document.
pub const NS: &str = "http://www.smpte-ra.org/ns/430-16/2017/FLM";
/// The scope of the device type tokens (ST 433); a suite's `SM` device carries it.
pub const DEVICE_TYPE_SCOPE: &str = "http://www.smpte-ra.org/schemas/433/2008/dcmlTypes/#device-type-tokens";
/// Largest FLM read.
const MAX_FLM: u64 = 8 << 20;

/// A Facility List Message: one facility with its auditoriums and devices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FacilityList {
    pub message_id: Option<Uuid>,
    /// The `IssueDate` text (an `xs:dateTime`).
    pub issue_date: Option<String>,
    pub facility: Facility,
    pub auditoriums: Vec<Auditorium>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facility {
    pub id: Option<String>,
    pub alternate_ids: Vec<String>,
    pub name: Option<String>,
    pub time_zone: Option<String>,
    pub circuit: Option<String>,
    pub contacts: usize,
    /// Devices of the facility as a whole (for instance a theatre management system).
    pub devices: Vec<Device>,
    /// `KDMDeliveryMethodList` entries, as the names of the delivery kinds each offers.
    pub kdm_delivery: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Auditorium {
    pub name: Option<String>,
    pub suites: Vec<Suite>,
    pub non_security_devices: Vec<Device>,
    pub supports_35mm: Option<bool>,
    /// The `ScreenAspectRatio` value.
    pub screen_aspect_ratio: Option<String>,
    pub audio_formats: Vec<String>,
}

/// A security manager and the devices a KDM for it may list (ST 430-16 5.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suite {
    pub devices: Vec<Device>,
}

impl Suite {
    /// The devices whose `DeviceTypeID` is `SM` (with the scope of the ST 433 tokens when given).
    pub fn security_managers(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|d| d.is_security_manager())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub type_id: Option<String>,
    pub type_scope: Option<String>,
    /// The `DeviceIdentifier` text (a certificate thumbprint or a name, see its `idtype`).
    pub identifier: Option<String>,
    pub identifier_kind: Option<String>,
    pub serial: Option<String>,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub is_active: Option<bool>,
    pub components: usize,
    /// The SHA-1 thumbprint (Base-64) of every `X509Certificate` of the `KeyInfoList`, in file order.
    pub certificate_thumbprints: Vec<String>,
    /// `Resolution` (`2K` or `4K`).
    pub resolution: Option<String>,
    /// The `WatermarkKind` of every `Watermarking` (`Picture` or `Audio`).
    pub watermarks: Vec<String>,
}

impl Device {
    pub fn is_security_manager(&self) -> bool {
        self.type_id.as_deref() == Some("SM") && self.type_scope.as_deref().is_none_or(|s| s == DEVICE_TYPE_SCOPE)
    }
}

/// Why a document is not an ST 430-16 FLM.
#[derive(Debug, thiserror::Error)]
pub enum FlmError {
    #[error("not a Facility List Message: {0}")]
    NotFlm(String),
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn children<'a, 'i>(n: Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| c.is_element() && c.tag_name().name() == name)
}

fn text(n: Node<'_, '_>) -> Option<String> {
    n.text().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn ctext(n: Node<'_, '_>, name: &str) -> Option<String> {
    child(n, name).and_then(text)
}

fn boolean(s: &str) -> Option<bool> {
    match s {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn device(n: Node<'_, '_>) -> Device {
    let type_node = child(n, "DeviceTypeID");
    let id_node = child(n, "DeviceIdentifier");
    let caps = child(n, "Capabilities");
    let mut thumbs = Vec::new();
    if let Some(list) = child(n, "KeyInfoList") {
        for cert in list.descendants().filter(|c| c.is_element() && c.tag_name().name() == "X509Certificate") {
            if let Some(t) = text(cert) {
                let compact: String = t.chars().filter(|c| !c.is_whitespace()).collect();
                use base64::Engine as _;
                if let Ok(der) = base64::engine::general_purpose::STANDARD.decode(compact.as_bytes()) {
                    thumbs.push(crate::sha1::base64(&crate::sha1::sha1(&der)));
                }
            }
        }
    }
    Device {
        type_id: type_node.and_then(text),
        type_scope: type_node.and_then(|t| t.attribute("scope")).map(str::to_string),
        identifier: id_node.and_then(text),
        identifier_kind: id_node.and_then(|i| i.attribute("idtype")).map(str::to_string),
        serial: ctext(n, "DeviceSerial"),
        manufacturer: ctext(n, "Manufacturer"),
        model: ctext(n, "ModelNumber"),
        is_active: ctext(n, "IsActive").and_then(|t| boolean(&t)),
        components: child(n, "ComponentList").map_or(0, |l| children(l, "Component").count()),
        certificate_thumbprints: thumbs,
        resolution: caps.and_then(|c| ctext(c, "Resolution")),
        watermarks: caps
            .and_then(|c| child(c, "WatermarkingList"))
            .map(|l| children(l, "Watermarking").filter_map(|w| ctext(w, "WatermarkKind")).collect())
            .unwrap_or_default(),
    }
}

fn devices(list: Option<Node<'_, '_>>) -> Vec<Device> {
    list.map(|l| children(l, "Device").map(device).collect()).unwrap_or_default()
}

/// Reads an ST 430-16 Facility List Message from `xml`.
pub fn read_flm(xml: &str) -> Result<FacilityList, FlmError> {
    let doc = crate::xml::parse(xml, Limits { max_bytes: MAX_FLM, max_nodes: 400_000 }).map_err(|e| FlmError::NotFlm(e.to_string()))?;
    let root = doc.root_element();
    if root.tag_name().name() != "FacilityListMessage" {
        return Err(FlmError::NotFlm(format!("root element {}", root.tag_name().name())));
    }
    if root.tag_name().namespace() != Some(NS) {
        return Err(FlmError::NotFlm(format!("the namespace is {:?}, ST 430-16 is {NS}", root.tag_name().namespace().unwrap_or(""))));
    }
    let info = child(root, "FacilityInfo").ok_or_else(|| FlmError::NotFlm("no FacilityInfo".into()))?;
    let kdm_delivery = info
        .children()
        .find(|c| c.is_element() && c.tag_name().name() == "Capabilities")
        .and_then(|c| child(c, "KDMDeliveryMethodList"))
        .map(|l| children(l, "DeliveryMethod").map(|m| m.children().filter(|c| c.is_element()).map(|c| c.tag_name().name().to_string()).collect()).collect())
        .unwrap_or_default();
    let facility = Facility {
        id: ctext(info, "FacilityID"),
        alternate_ids: child(info, "AlternateFacilityIDList").map(|l| children(l, "AlternateFacilityID").filter_map(text).collect()).unwrap_or_default(),
        name: ctext(info, "FacilityName"),
        time_zone: ctext(info, "FacilityTimeZone"),
        circuit: ctext(info, "Circuit"),
        contacts: child(info, "ContactList").map_or(0, |l| children(l, "Contact").count()),
        devices: devices(child(info, "DeviceList")),
        kdm_delivery,
    };
    let auditoriums = child(root, "AuditoriumList")
        .map(|l| {
            children(l, "Auditorium")
                .map(|a| {
                    let caps = child(a, "Capabilities");
                    Auditorium {
                        name: ctext(a, "AuditoriumNumberOrName"),
                        suites: child(a, "SuiteList")
                            .map(|l| children(l, "Suite").map(|s| Suite { devices: children(s, "Device").map(device).collect() }).collect())
                            .unwrap_or_default(),
                        non_security_devices: devices(child(a, "NonSecurityDeviceList")),
                        supports_35mm: caps.and_then(|c| ctext(c, "Supports35MM")).and_then(|t| boolean(&t)),
                        screen_aspect_ratio: caps.and_then(|c| ctext(c, "ScreenAspectRatio")),
                        audio_formats: caps
                            .and_then(|c| child(c, "AudioFormatList"))
                            .map(|l| children(l, "AudioFormat").filter_map(text).collect())
                            .unwrap_or_default(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(FacilityList { message_id: ctext(root, "MessageId").and_then(|t| Uuid::parse_lenient(&t)), issue_date: ctext(root, "IssueDate"), facility, auditoriums })
}

impl FacilityList {
    /// What the document breaks of ST 430-16 (structure only, never a certificate check).
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.message_id.is_none() {
            out.push("the MessageId is missing or not a UUID".to_string());
        }
        if self.facility.id.is_none() {
            out.push("FacilityInfo has no FacilityID".into());
        }
        if self.facility.name.is_none() {
            out.push("FacilityInfo has no FacilityName".into());
        }
        if self.facility.circuit.is_none() {
            out.push("FacilityInfo has no Circuit".into());
        }
        let mut seen: Vec<&str> = Vec::new();
        for d in &self.facility.devices {
            match d.identifier.as_deref() {
                None => out.push("the facility has a device without a DeviceIdentifier".to_string()),
                Some(id) if seen.contains(&id) => out.push(format!("the DeviceIdentifier {id} is used by two devices")),
                Some(id) => seen.push(id),
            }
        }
        for (a, aud) in self.auditoriums.iter().enumerate() {
            let at = aud.name.as_deref().map_or_else(|| format!("auditorium {}", a + 1), |n| format!("auditorium '{n}'"));
            for (s, suite) in aud.suites.iter().enumerate() {
                let sm = suite.security_managers().count();
                if sm != 1 {
                    out.push(format!("{at}, suite {}: {sm} security managers (DeviceTypeID SM), ST 430-16 5.7 asks for exactly one", s + 1));
                }
            }
            for d in aud.suites.iter().flat_map(|s| &s.devices).chain(&aud.non_security_devices) {
                match d.identifier.as_deref() {
                    None => out.push(format!("{at}: a device has no DeviceIdentifier")),
                    Some(id) if seen.contains(&id) => out.push(format!("{at}: the DeviceIdentifier {id} is used by two devices")),
                    Some(id) => seen.push(id),
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
