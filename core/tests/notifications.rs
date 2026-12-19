use tessera_core::code;

#[derive(serde::Deserialize)]
struct Fixture {
    app: String,
    title: String,
    text: String,
    expected_code: Option<String>,
    expected_link: Option<String>,
}

#[test]
fn real_mailbox_notifications_give_the_code_or_the_confirmation_link() {
    let fixtures: Vec<Fixture> = serde_json::from_str(include_str!("fixtures/mail_notifications.json")).unwrap();
    assert!(fixtures.len() >= 6);
    for fixture in fixtures {
        let notice = code::notification(&fixture.app, &fixture.title, &fixture.text);
        assert_eq!(notice.code, fixture.expected_code, "{} / {}", fixture.title, fixture.text);
        assert_eq!(notice.link, fixture.expected_link, "{} / {}", fixture.title, fixture.text);
        assert_eq!(notice.service.as_deref(), Some(fixture.app.as_str()));
        assert!(notice.sender.is_some());
    }
}
