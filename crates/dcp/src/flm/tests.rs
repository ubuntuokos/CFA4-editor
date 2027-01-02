use super::*;

fn device(kind: &str, id: &str, extra: &str) -> String {
    format!(
        "<Device><DeviceTypeID scope=\"{DEVICE_TYPE_SCOPE}\">{kind}</DeviceTypeID><DeviceIdentifier idtype=\"CertThumbprint\">{id}</DeviceIdentifier>\
         <Manufacturer>Acme</Manufacturer><ModelNumber>X1</ModelNumber><IsActive>true</IsActive>{extra}</Device>"
    )
}

fn flm(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><FacilityListMessage xmlns=\"{NS}\" xmlns:ds=\"http://www.w3.org/2000/09/xmldsig#\">\
         <MessageId>urn:uuid:11111111-2222-3333-4444-555555555555</MessageId><IssueDate>2027-01-02T10:00:00Z</IssueDate>\
         <FacilityInfo><FacilityID>urn:x-facility:abc</FacilityID><FacilityName>Rex</FacilityName><Circuit>Indie</Circuit>\
         <AlternateFacilityIDList><AlternateFacilityID>urn:x-facility:old</AlternateFacilityID></AlternateFacilityIDList>\
         <ContactList><Contact><Name>A</Name></Contact></ContactList>\
         <Capabilities><KDMDeliveryMethodList><DeliveryMethod><Email><EmailAddress>k@x.org</EmailAddress></Email><TKR>true</TKR></DeliveryMethod></KDMDeliveryMethodList></Capabilities>\
         </FacilityInfo><AuditoriumList>{body}</AuditoriumList></FacilityListMessage>"
    )
}

fn auditorium(name: &str, suites: &[String], other: &str) -> String {
    let s: String = suites.iter().map(|d| format!("<Suite>{d}</Suite>")).collect();
    format!(
        "<Auditorium><AuditoriumNumberOrName>{name}</AuditoriumNumberOrName><SuiteList>{s}</SuiteList>\
         <NonSecurityDeviceList>{other}</NonSecurityDeviceList>\
         <Capabilities><Supports35MM>false</Supports35MM><ScreenAspectRatio>2.39</ScreenAspectRatio><AudioFormatList><AudioFormat>5.1</AudioFormat></AudioFormatList></Capabilities></Auditorium>"
    )
}

#[test]
fn a_facility_list_is_read() {
    let projector = device(
        "PRJ",
        "AAA=",
        "<Capabilities><Resolution>4K</Resolution><WatermarkingList><Watermarking><WatermarkManufacturer>W</WatermarkManufacturer><WatermarkKind>Picture</WatermarkKind></Watermarking></WatermarkingList></Capabilities>",
    );
    let suite = [device("SM", "BBB=", ""), projector].concat();
    let f = read_flm(&flm(&auditorium("1", &[suite], &device("MDA", "CCC=", "")))).unwrap();
    assert_eq!(f.message_id, Uuid::parse("urn:uuid:11111111-2222-3333-4444-555555555555"));
    assert_eq!(f.facility.id.as_deref(), Some("urn:x-facility:abc"));
    assert_eq!((f.facility.alternate_ids.len(), f.facility.contacts), (1, 1));
    assert_eq!(f.facility.kdm_delivery, [vec!["Email".to_string(), "TKR".to_string()]]);
    let a = &f.auditoriums[0];
    assert_eq!(
        (a.name.as_deref(), a.supports_35mm, a.screen_aspect_ratio.as_deref(), a.audio_formats.as_slice()),
        (Some("1"), Some(false), Some("2.39"), ["5.1".to_string()].as_slice())
    );
    assert_eq!(a.suites[0].security_managers().count(), 1);
    let prj = &a.suites[0].devices[1];
    assert_eq!((prj.type_id.as_deref(), prj.resolution.as_deref(), prj.watermarks.as_slice()), (Some("PRJ"), Some("4K"), ["Picture".to_string()].as_slice()));
    assert_eq!(prj.manufacturer.as_deref(), Some("Acme"));
    assert_eq!(a.non_security_devices.len(), 1);
    assert_eq!(f.problems(), Vec::<String>::new());
}

#[test]
fn certificate_chains_are_read_as_thumbprints() {
    // the thumbprint of three bytes 0x01 0x02 0x03: SHA-1 of those bytes
    let info = "<KeyInfoList><ds:KeyInfo><ds:X509Data><ds:X509Certificate>AQID</ds:X509Certificate></ds:X509Data></ds:KeyInfo></KeyInfoList>";
    let f = read_flm(&flm(&auditorium("1", &[device("SM", "BBB=", info)], ""))).unwrap();
    let want = crate::sha1::base64(&crate::sha1::sha1(&[1, 2, 3]));
    assert_eq!(f.auditoriums[0].suites[0].devices[0].certificate_thumbprints, [want]);
}

#[test]
fn structure_problems_are_named() {
    // a suite without a security manager, and with two
    let none = device("PRJ", "A1", "");
    let two = [device("SM", "A2", ""), device("SM", "A3", "")].concat();
    // a repeated identifier, and a device without one
    let dup = device("MDA", "A1", "");
    let bare = "<Device><DeviceTypeID>MDA</DeviceTypeID><Manufacturer>x</Manufacturer><ModelNumber>1</ModelNumber><IsActive>true</IsActive></Device>";
    let f = read_flm(&flm(&auditorium("Big", &[none, two], &format!("{dup}{bare}")))).unwrap();
    let p = f.problems();
    assert!(p.iter().any(|m| m.contains("suite 1: 0 security managers")), "{p:?}");
    assert!(p.iter().any(|m| m.contains("suite 2: 2 security managers")), "{p:?}");
    assert!(p.iter().any(|m| m.contains("the DeviceIdentifier A1 is used by two devices")), "{p:?}");
    assert!(p.iter().any(|m| m.contains("a device has no DeviceIdentifier")), "{p:?}");
    // an SM token from another vocabulary is no security manager
    let mut d = read_flm(&flm(&auditorium("1", &[device("SM", "A", "")], ""))).unwrap();
    d.auditoriums[0].suites[0].devices[0].type_scope = Some("urn:other".into());
    assert!(d.problems().iter().any(|m| m.contains("0 security managers")));
}

#[test]
fn other_documents_are_refused() {
    assert!(matches!(read_flm("<Other/>"), Err(FlmError::NotFlm(m)) if m.contains("root element Other")));
    let old = flm("").replace(NS, "http://www.smpte-ra.org/schemas/430-7/2008/FLM");
    assert!(matches!(read_flm(&old), Err(FlmError::NotFlm(m)) if m.contains("the namespace is")));
    assert!(read_flm("not xml").is_err());
    let no_info = format!("<FacilityListMessage xmlns=\"{NS}\"/>");
    assert!(matches!(read_flm(&no_info), Err(FlmError::NotFlm(m)) if m.contains("no FacilityInfo")));
}
