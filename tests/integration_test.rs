use voip::{parse, SipClass, SipMessage, SipMethod};

#[test]
fn sip_register_roundtrip_fields() {
    // Arrange
    let wire = b"REGISTER sip:example.com SIP/2.0\r\nVia: SIP/2.0/TCP h\r\nFrom: <sip:a@x>;tag=9\r\nTo: <sip:a@x>\r\nCall-ID: reg-1\r\nCSeq: 2 REGISTER\r\nContact: <sip:a@192.0.2.5>\r\nExpires: 3600\r\nContent-Length: 0\r\n\r\n";
    // Act
    let (msg, used) = parse(wire).unwrap();
    // Assert
    match msg {
        SipMessage::Request { method, .. } => assert_eq!(method, SipMethod::Register),
        _ => panic!("expected request"),
    }
    assert_eq!(msg.header("expires"), Some("3600"));
    assert_eq!(used, wire.len());
    assert_eq!(SipClass::from_code(404), Some(SipClass::ClientErr));
    assert_eq!(SipClass::from_code(99), None);
}
