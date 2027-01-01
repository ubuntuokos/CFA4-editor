use super::*;
use crate::kdm_form::{ASSUME_TRUST, read_kdm_info};

const K1: &str = "urn:uuid:aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const K2: &str = "urn:uuid:bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const SC: &str = "http://www.smpte-ra.org/430-1/2006/KDM#kdm-key-type";

fn xml(keys: &[(&str, &str, &str)], flags: &[&str], digests: &[&str], authenticator: Option<&str>) -> String {
    let typed: String =
        keys.iter().map(|(t, id, scope)| format!("<TypedKeyId><KeyType scope=\"{scope}\">{t}</KeyType><KeyId>{id}</KeyId></TypedKeyId>")).collect();
    let fm = if flags.is_empty() {
        String::new()
    } else {
        format!(
            "<ForensicMarkFlagList>{}</ForensicMarkFlagList>",
            flags.iter().map(|f| format!("<ForensicMarkFlag>{f}</ForensicMarkFlag>")).collect::<String>()
        )
    };
    let ca = authenticator.map(|a| format!("<ContentAuthenticator>{a}</ContentAuthenticator>")).unwrap_or_default();
    let enc: String = digests
        .iter()
        .map(|d| {
            if d.is_empty() {
                "<EncryptedKey><EncryptionMethod/></EncryptedKey>".to_string()
            } else {
                format!("<EncryptedKey><EncryptionMethod><DigestMethod Algorithm=\"{d}\"/></EncryptionMethod></EncryptedKey>")
            }
        })
        .collect();
    format!(
        r#"<DCinemaSecurityMessage xmlns="http://www.smpte-ra.org/schemas/430-3/2006/ETM"><AuthenticatedPublic Id="a"><MessageId>urn:uuid:22222222-2222-2222-2222-222222222222</MessageId><IssueDate>2026-06-01T00:00:00+00:00</IssueDate>
<RequiredExtensions><KDMRequiredExtensions xmlns="http://www.smpte-ra.org/schemas/430-1/2006/KDM"><CompositionPlaylistId>urn:uuid:11111111-1111-1111-1111-111111111111</CompositionPlaylistId>
<AuthorizedDeviceInfo><DeviceList><CertificateThumbprint>{ASSUME_TRUST}</CertificateThumbprint></DeviceList></AuthorizedDeviceInfo>
{ca}<KeyIdList>{typed}</KeyIdList>{fm}</KDMRequiredExtensions></RequiredExtensions></AuthenticatedPublic><AuthenticatedPrivate Id="b">{enc}</AuthenticatedPrivate></DCinemaSecurityMessage>"#
    )
}

const SHA1: &str = "http://www.w3.org/2000/09/xmldsig#sha1";

fn run(keys: &[(&str, &str, &str)], flags: &[&str], digests: &[&str]) -> Vec<KdmFinding> {
    check_public(&read_kdm_info(&xml(keys, flags, digests, None)).unwrap())
}

fn rules(f: &[KdmFinding], rule: &str, sev: Severity) -> usize {
    f.iter().filter(|x| x.rule == rule && x.severity == sev).count()
}

#[test]
fn a_clean_kdm_has_no_findings() {
    let f = run(&[("MDIK", K1, SC), ("MDAK", K2, SC)], &["http://www.smpte-ra.org/430-1/2006/KDM#mrkflg-audio-disable"], &[SHA1, SHA1]);
    assert!(f.is_empty(), "{f:?}");
}

#[test]
fn key_types_are_checked() {
    assert_eq!(rules(&run(&[("mdik", K1, SC)], &[], &[SHA1]), KDM_TYPE, Severity::Fail), 1);
    assert_eq!(rules(&run(&[("MDIKX", K1, SC)], &[], &[SHA1]), KDM_TYPE, Severity::Fail), 1);
    assert_eq!(rules(&run(&[("ZZZZ", K1, SC)], &[], &[SHA1]), KDM_TYPE, Severity::Info), 1);
    // an MDMK names the key it protects in its scope
    let ok = format!("http://www.smpte-ra.org/430-1/2017/KDM#mic-key-type-{}", &K1[9..]);
    assert!(run(&[("MDIK", K1, SC), ("MDMK", K2, &ok)], &[], &[SHA1, SHA1]).is_empty());
    assert_eq!(rules(&run(&[("MDMK", K2, SC)], &[], &[SHA1]), KDM_TYPE, Severity::Fail), 1);
    let unknown = "http://www.smpte-ra.org/430-1/2017/KDM#mic-key-type-urn:uuid:cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    assert_eq!(rules(&run(&[("MDMK", K2, unknown)], &[], &[SHA1]), KDM_TYPE, Severity::Fail), 1);
}

#[test]
fn forensic_marking_flags_are_checked() {
    let a = "http://www.smpte-ra.org/430-1/2006/KDM#mrkflg-audio-disable";
    assert_eq!(rules(&run(&[("MDAK", K1, SC)], &[a, a], &[SHA1]), KDM_FM, Severity::Fail), 1);
    let mdx = format!("http://www.smpte-ra.org/430-1/2017/KDM#mrkflg-mdx1-{}-disable", &K1[9..]);
    assert!(run(&[("MDX1", K1, SC)], &[&mdx], &[SHA1]).is_empty());
    assert_eq!(rules(&run(&[("MDIK", K1, SC)], &[&mdx], &[SHA1]), KDM_FM, Severity::Fail), 1);
    let enh = "http://www.smpte-ra.org/430-1/2019/KDM#mrkflg-enh-audio-disable";
    assert_eq!(rules(&run(&[("MDAK", K1, SC)], &[enh], &[SHA1]), KDM_FM, Severity::Fail), 1);
    assert!(run(&[("MDEK", K1, SC)], &[enh], &[SHA1]).is_empty());
    let dci = "http://www.dcimovies.com/430-1/2006/KDM#mrkflg-audio-disable-above-channel-12";
    assert!(run(&[("MDAK", K1, SC)], &[dci], &[SHA1]).is_empty());
    assert_eq!(rules(&run(&[("MDAK", K1, SC)], &["http://example.com/x"], &[SHA1]), KDM_FM, Severity::Info), 1);
}

#[test]
fn the_digest_method_must_be_sha1() {
    assert_eq!(rules(&run(&[("MDIK", K1, SC)], &[], &[""]), KDM_PAYLOAD, Severity::Fail), 1);
    assert_eq!(rules(&run(&[("MDIK", K1, SC)], &[], &["http://www.w3.org/2001/04/xmlenc#sha256"]), KDM_PAYLOAD, Severity::Fail), 1);
}

#[test]
fn the_content_authenticator_is_matched_against_the_cpl_chain() {
    use base64::Engine as _;
    let tp = [7u8; 20];
    let b64 = base64::engine::general_purpose::STANDARD.encode(tp);
    let info = read_kdm_info(&xml(&[("MDIK", K1, SC)], &[], &[SHA1], Some(&b64))).unwrap();
    assert!(check_content_authenticator(&info, &[[1; 20], tp]).is_empty());
    assert_eq!(rules(&check_content_authenticator(&info, &[[1; 20]]), KDM_CA, Severity::Warning), 1);
    let bad = read_kdm_info(&xml(&[("MDIK", K1, SC)], &[], &[SHA1], Some("not base64"))).unwrap();
    assert_eq!(rules(&check_content_authenticator(&bad, &[tp]), KDM_CA, Severity::Fail), 1);
    let none = read_kdm_info(&xml(&[("MDIK", K1, SC)], &[], &[SHA1], None)).unwrap();
    assert!(check_content_authenticator(&none, &[]).is_empty());
}

fn key(id: &str, kind: &str, cpl: &str, from: &str) -> KdmKey {
    KdmKey {
        key_id: Uuid::parse_lenient(id).unwrap(),
        key_type: kind.into(),
        cpl_id: Uuid::parse_lenient(cpl).unwrap(),
        not_before: from.into(),
        not_after: "2027-01-01T00:00:00+00:00".into(),
        signer_thumbprint: [0; 20],
        key: [0; 16],
    }
}

#[test]
fn the_opened_blocks_are_compared_with_the_public_part() {
    let info = read_kdm_info(&xml(&[("MDIK", K1, SC)], &[], &[SHA1], None)).unwrap();
    let cpl = "urn:uuid:11111111-1111-1111-1111-111111111111";
    let good = key(K1, "MDIK", cpl, "2026-01-01T00:00:00+00:00");
    assert!(check_payload(&info, std::slice::from_ref(&good)).is_empty());
    assert_eq!(rules(&check_payload(&info, &[key(K1, "MDAK", cpl, "2026-01-01T00:00:00+00:00")]), KDM_PAYLOAD, Severity::Warning), 1);
    assert_eq!(
        rules(
            &check_payload(&info, &[key(K1, "MDIK", "urn:uuid:99999999-9999-4999-8999-999999999999", "2026-01-01T00:00:00+00:00")]),
            KDM_PAYLOAD,
            Severity::Warning
        ),
        1
    );
    assert_eq!(rules(&check_payload(&info, &[key(K1, "MDIK", cpl, "2026-01-01T00:00:00Z")]), KDM_PAYLOAD, Severity::Fail), 1);
    assert_eq!(
        rules(&check_payload(&info, &[key(K2, "MDIK", cpl, "2026-01-01T00:00:00+00:00")]), KDM_PAYLOAD, Severity::Warning),
        2,
        "an unlisted block and a listed key with no block"
    );
    assert_eq!(rules(&check_payload(&info, &[]), KDM_PAYLOAD, Severity::Warning), 1);
}
