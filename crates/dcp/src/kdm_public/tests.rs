use super::*;

const CPL: &str = "11111111-1111-1111-1111-111111111111";
const KEY_A: &str = "5a5a5a5a-5a5a-5a5a-5a5a-5a5a5a5a5a5a";
const KEY_B: &str = "6b6b6b6b-6b6b-6b6b-6b6b-6b6b6b6b6b6b";
/// A marker standing for key material: it must never come out of the reader.
const SECRET: &str = "U0VDUkVULUtFWS1NQVRFUklBTC1ET05PVC1MRUFL";

fn now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-11-12T08:00:00+00:00").unwrap().with_timezone(&Utc)
}

fn kdm(cpl: &str, key_ids: &[(&str, &str)]) -> String {
    let typed: String = key_ids
        .iter()
        .map(|(t, id)| {
            format!("<TypedKeyId><KeyType scope=\"http://www.smpte-ra.org/430-1/2006/KDM#kdm-key-type\">{t}</KeyType><KeyId>urn:uuid:{id}</KeyId></TypedKeyId>")
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<DCinemaSecurityMessage xmlns="http://www.smpte-ra.org/schemas/430-3/2006/ETM" xmlns:dsig="http://www.w3.org/2000/09/xmldsig#">
  <AuthenticatedPublic Id="ID_AuthenticatedPublic">
    <MessageId>urn:uuid:22222222-2222-2222-2222-222222222222</MessageId>
    <AnnotationText>Test KDM</AnnotationText>
    <RequiredExtensions>
      <KDMRequiredExtensions xmlns="http://www.smpte-ra.org/schemas/430-1/2006/KDM">
        <Recipient><X509IssuerSerial><dsig:X509IssuerName>CN=.ca,O=test</dsig:X509IssuerName><dsig:X509SerialNumber>7</dsig:X509SerialNumber></X509IssuerSerial><X509SubjectName>CN=SM.server,O=test</X509SubjectName></Recipient>
        <CompositionPlaylistId>urn:uuid:{cpl}</CompositionPlaylistId>
        <ContentTitleText>Test Feature</ContentTitleText>
        <ContentKeysNotValidBefore>2026-11-01T00:00:00+00:00</ContentKeysNotValidBefore>
        <ContentKeysNotValidAfter>2026-12-01T00:00:00+00:00</ContentKeysNotValidAfter>
        <KeyIdList>{typed}</KeyIdList>
      </KDMRequiredExtensions>
    </RequiredExtensions>
  </AuthenticatedPublic>
  <AuthenticatedPrivate Id="ID_AuthenticatedPrivate"><enc:EncryptedKey xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:CipherData><enc:CipherValue>{SECRET}</enc:CipherValue></enc:CipherData></enc:EncryptedKey></AuthenticatedPrivate>
</DCinemaSecurityMessage>"#
    )
}

#[test]
fn reads_the_public_part_without_a_key() {
    let k = read_public(&kdm(CPL, &[("MDIK", KEY_A), ("MDAK", KEY_B)]), Limits::default(), now()).unwrap();
    assert_eq!(k.cpl_id, Uuid::parse_lenient(CPL));
    assert_eq!(k.content_title.as_deref(), Some("Test Feature"));
    assert_eq!(k.annotation.as_deref(), Some("Test KDM"));
    assert_eq!(k.keys.len(), 2);
    assert_eq!((k.keys[0].key_type.as_str(), k.keys[0].key_id), ("MDIK", Uuid::parse_lenient(KEY_A).unwrap()));
    assert_eq!(k.keys[1].key_id, Uuid::parse_lenient(KEY_B).unwrap());
    let r = k.recipient.as_ref().unwrap();
    assert_eq!(
        (r.issuer_name.as_deref(), r.serial_number.as_deref(), r.subject_name.as_deref()),
        (Some("CN=.ca,O=test"), Some("7"), Some("CN=SM.server,O=test"))
    );
    assert_eq!(k.encrypted_key_blocks, 1);
    assert_eq!(k.signature, Signature::Missing);
    let (from, to) = k.window().unwrap();
    assert!(from < now() && now() < to);
}

#[test]
fn no_key_material_reaches_the_result() {
    let k = read_public(&kdm(CPL, &[("MDIK", KEY_A)]), Limits::default(), now()).unwrap();
    assert!(!format!("{k:?}").contains(SECRET));
    // nor an error message: a KDM damaged after the private part is read
    let damaged = kdm(CPL, &[]).replace("<AuthenticatedPublic", "<Other").replace("</AuthenticatedPublic>", "</Other>");
    let e = read_public(&damaged, Limits::default(), now()).unwrap_err().to_string();
    assert!(!e.contains(SECRET), "{e}");
}

#[test]
fn bad_inputs_are_errors_not_panics() {
    for bad in ["", "not xml", "<a/>", "<DCinemaSecurityMessage/>", "<DCinemaSecurityMessage><AuthenticatedPublic/></DCinemaSecurityMessage>"] {
        assert!(read_public(bad, Limits::default(), now()).is_err(), "{bad:?}");
    }
    // a KDM without a key list or recipient is read, the gaps are visible
    let k = read_public(&kdm(CPL, &[]).replace("<KeyIdList></KeyIdList>", ""), Limits::default(), now()).unwrap();
    assert!(k.keys.is_empty());
    // a key id that is no UUID is skipped, not guessed
    let k = read_public(&kdm(CPL, &[("MDIK", "not-a-uuid")]), Limits::default(), now()).unwrap();
    assert!(k.keys.is_empty());
    // a date that is no date has no window
    let k = read_public(&kdm(CPL, &[]).replace("2026-11-01T00:00:00+00:00", "yesterday"), Limits::default(), now()).unwrap();
    assert!(k.window().is_none() && k.not_before.as_deref() == Some("yesterday"));
}

#[test]
fn size_and_node_limits_hold() {
    let big = format!("{}{}", kdm(CPL, &[("MDIK", KEY_A)]), " ".repeat(5 << 20));
    assert!(read_public(&big, Limits::default(), now()).is_err());
    assert!(read_public(&kdm(CPL, &[("MDIK", KEY_A)]), Limits { max_bytes: 100, max_nodes: 10 }, now()).is_err());
}

/// The same signature results as `open_kdm` gives (needs openssl and xmlsec1, else skipped).
#[test]
fn signature_is_checked_like_open_kdm() {
    let Some(signer) = crate::testing::Signed::new("kdm-public") else { return };
    let unsigned = kdm(CPL, &[("MDIK", KEY_A)]);
    let template = unsigned.replace("</DCinemaSecurityMessage>", &format!("{}\n</DCinemaSecurityMessage>", crate::testing::TEMPLATE_SIGNATURE));
    let signed = signer.sign(&template);
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let at = DateTime::from_timestamp(secs, 0).unwrap();
    let k = read_public(&signed, Limits::default(), at).unwrap();
    assert_eq!(k.signature, Signature::Valid { chain: vec!["CS.signer".into(), ".inter".into(), ".root".into()] });
    let changed = read_public(&signed.replace("Test Feature", "Other Feature"), Limits::default(), at).unwrap();
    assert!(matches!(&changed.signature, Signature::Invalid(e) if e.contains("ID_AuthenticatedPublic")), "{:?}", changed.signature);
    let late = read_public(&signed, Limits::default(), at - chrono::Duration::days(2)).unwrap();
    assert!(matches!(&late.signature, Signature::Untrusted { problem, .. } if problem.contains("not valid at")), "{:?}", late.signature);
    assert!(!format!("{k:?}").contains(SECRET));
}
