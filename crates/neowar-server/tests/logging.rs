mod common;

use common::*;

#[tokio::test]
async fn each_request_is_logged_under_its_own_id_without_its_secrets() {
    let (log, _guard) = capture_log();
    let app = TestApp::spawn().await;
    // Signs in and changes the password.
    let admin = app.admin().await;
    admin.me().await.unwrap();
    let wrong = "a-wrong-password";
    app.client.login(ADMIN, wrong).await.unwrap_err();
    let token = app.client.login(ADMIN, ADMIN_PASSWORD).await.unwrap().token;

    let text = log.text();
    let requests: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("request{id="))
        .collect();
    let count = |what: &str, status: &str| {
        let matches = |line: &&&str| line.contains(what) && line.contains(status);
        requests.iter().filter(matches).count()
    };
    assert_eq!(count("method=POST path=/api/auth/login}", "status=200"), 2);
    assert_eq!(count("method=POST path=/api/auth/login}", "status=401"), 1);
    assert_eq!(
        count("method=POST path=/api/auth/password}", "status=204"),
        1
    );
    assert_eq!(count("method=GET path=/api/me}", "status=200"), 1);
    assert!(requests.iter().all(|line| line.contains(" ms=")), "{text}");

    // Each call has an id of its own.
    let id = |line: &&str| {
        line.split("request{id=")
            .nth(1)
            .unwrap()
            .split(' ')
            .next()
            .map(str::to_owned)
    };
    let mut ids: Vec<_> = requests.iter().map(id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), requests.len());

    for secret in [ADMIN_PRESET_PASSWORD, ADMIN_PASSWORD, wrong, &token] {
        assert!(!text.contains(secret), "a secret is in the log");
    }
}
