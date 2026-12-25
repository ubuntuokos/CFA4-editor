use super::*;

fn kdm(devices: &[&str], authenticator: bool, issue: &str, flags: &[&str], issuer: &str) -> String {
    let devs: String = devices.iter().map(|d| format!("<CertificateThumbprint>{d}</CertificateThumbprint>")).collect();
    let ca = if authenticator { "<ContentAuthenticator>AAAAAAAAAAAAAAAAAAAAAAAAAAA=</ContentAuthenticator>" } else { "" };
    let fm = if flags.is_empty() {
        String::new()
    } else {
        format!(
            "<ForensicMarkFlagList>{}</ForensicMarkFlagList>",
            flags.iter().map(|f| format!("<ForensicMarkFlag>{f}</ForensicMarkFlag>")).collect::<String>()
        )
    };
    format!(
        r#"<DCinemaSecurityMessage xmlns="http://www.smpte-ra.org/schemas/430-3/2006/ETM">
<AuthenticatedPublic Id="a"><MessageId>urn:uuid:22222222-2222-2222-2222-222222222222</MessageId>
<IssueDate>{issue}</IssueDate>{issuer}
<RequiredExtensions><KDMRequiredExtensions xmlns="http://www.smpte-ra.org/schemas/430-1/2006/KDM">
<CompositionPlaylistId>urn:uuid:11111111-1111-1111-1111-111111111111</CompositionPlaylistId>
<ContentTitleText>t</ContentTitleText>
<AuthorizedDeviceInfo><DeviceListIdentifier>urn:uuid:33333333-3333-3333-3333-333333333333</DeviceListIdentifier><DeviceList>{devs}</DeviceList></AuthorizedDeviceInfo>
<ContentKeysNotValidBefore>2026-01-01T00:00:00+00:00</ContentKeysNotValidBefore><ContentKeysNotValidAfter>2027-01-01T00:00:00+00:00</ContentKeysNotValidAfter>
{ca}{fm}</KDMRequiredExtensions></RequiredExtensions></AuthenticatedPublic><AuthenticatedPrivate Id="b"/></DCinemaSecurityMessage>"#
    )
}

const SPB1: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAA=";
const SPB2: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBB=";

fn form(devices: &[&str], ca: bool) -> KdmForm {
    read_kdm_info(&kdm(devices, ca, "2026-06-01T00:00:00+00:00", &[], "")).unwrap().form
}

#[test]
fn the_five_formulations_are_told_apart() {
    assert_eq!(form(&[SPB1], false), KdmForm::Transitional1);
    assert_eq!(form(&[ASSUME_TRUST], false), KdmForm::ModifiedTransitional1);
    assert_eq!(form(&[SPB1, SPB2], false), KdmForm::MultipleModifiedTransitional1);
    assert_eq!(form(&[ASSUME_TRUST], true), KdmForm::DciAny);
    assert_eq!(form(&[SPB1], true), KdmForm::DciSpecific);
    assert_eq!(form(&[SPB1, SPB2], true), KdmForm::DciSpecific);
}

#[test]
fn the_assume_trust_thumbprint_is_the_sha1_of_nothing() {
    use base64::Engine as _;
    assert_eq!(
        base64::engine::general_purpose::STANDARD.encode({
            let mut h = crate::sha1::Sha1::new();
            h.update(b"");
            h.finish()
        }),
        ASSUME_TRUST
    );
}

#[test]
fn the_form_decides_what_it_can_be_used_for() {
    assert!(KdmForm::DciAny.is_dci() && !KdmForm::DciAny.allows_interop());
    assert!(KdmForm::ModifiedTransitional1.allows_interop() && !KdmForm::ModifiedTransitional1.allows_multiple_spb());
    assert!(KdmForm::MultipleModifiedTransitional1.allows_multiple_spb() && KdmForm::DciSpecific.allows_multiple_spb());
    assert!(!KdmForm::DciAny.allows_multiple_spb());
    assert!(KdmForm::Transitional1.is_deprecated() && !KdmForm::DciAny.is_deprecated());
    assert!(pairing_problem(KdmForm::DciSpecific, true).is_some());
    assert!(pairing_problem(KdmForm::DciSpecific, false).is_none());
    assert!(pairing_problem(KdmForm::ModifiedTransitional1, true).is_none());
}

#[test]
fn flags_dates_and_tkr_are_read() {
    let f = "http://www.smpte-ra.org/430-1/2006/KDM#mrkflg-audio-disable";
    let issuer = r#"<Issuer language="x-TKR">x</Issuer>"#;
    let info = read_kdm_info(&kdm(&[ASSUME_TRUST], true, "2026-06-01T12:00:00+02:00", &[f], issuer)).unwrap();
    assert_eq!(info.forensic_flags, vec![f.to_string()]);
    assert!(info.theater_key_retrieval);
    assert_eq!(info.issue_date.unwrap().to_rfc3339(), "2026-06-01T10:00:00+00:00");
    assert_eq!(info.content_authenticator.as_deref(), Some(SPB1));
    assert!(info.cpl_id.is_some() && info.message_id.is_some());
    assert!(!read_kdm_info(&kdm(&[ASSUME_TRUST], false, "2026-06-01T00:00:00+00:00", &[], "")).unwrap().theater_key_retrieval);
}

#[test]
fn bad_input_is_an_error_not_a_panic() {
    assert!(read_kdm_info("not xml").is_err());
    assert!(read_kdm_info("<Other/>").is_err());
    assert!(read_kdm_info(&kdm(&[], false, "2026-06-01T00:00:00+00:00", &[], "")).is_err());
}

#[test]
fn the_authoritative_kdm_is_the_latest_valid_one() {
    let now = DateTime::parse_from_rfc3339("2026-06-15T00:00:00+00:00").unwrap().with_timezone(&Utc);
    let make = |issue: &str| read_kdm_info(&kdm(&[ASSUME_TRUST], false, issue, &[], "")).unwrap();
    assert_eq!(authoritative(&[], now), Authoritative::None);
    let a = make("2026-05-01T00:00:00+00:00");
    let b = make("2026-06-01T00:00:00+00:00");
    assert_eq!(authoritative(std::slice::from_ref(&a), now), Authoritative::One(0));
    assert_eq!(authoritative(&[a.clone(), b.clone()], now), Authoritative::One(1));
    assert_eq!(authoritative(&[b.clone(), b.clone()], now), Authoritative::Tie(vec![0, 1]));
    let mut expired = b.clone();
    expired.not_after = Some(now - chrono::Duration::days(1));
    assert_eq!(authoritative(&[a, expired], now), Authoritative::One(0));
}
