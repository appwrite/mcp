use appwrite_console::{
    Client,
    services::{Account, Organizations, Project, Storage},
};
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path},
};
#[tokio::test]
async fn console_credentials_and_models() {
    let server = MockServer::start().await;
    let base = format!("{}/v1", server.uri());
    Mock::given(method("GET"))
        .and(path("/v1/account"))
        .and(header("authorization", "Bearer fixture"))
        .and(header("x-appwrite-project", "console"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"$id":"caller","name":"Fixture","prefs":{}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET")).and(path("/v1/organizations")).and(header("authorization","Bearer fixture")).and(header("x-appwrite-project","console"))
 .respond_with(ResponseTemplate::new(200).set_body_json(json!({"total":1,"teams":[{"$id":"team","prefs":{},"billingPlanDetails":{"group":"free","addons":{},"supportedAddons":{}}}]}))).expect(1).mount(&server).await;
    Mock::given(method("GET"))
        .and(path("/v1/storage/buckets"))
        .and(header("x-appwrite-key", "fixture"))
        .and(header("x-appwrite-project", "project"))
        .and(header("x-appwrite-environment", "qa"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"total":1,"buckets":[{"$id":"test"}]})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/project"))
        .and(header("x-appwrite-project", "project"))
        .and(header("x-appwrite-mode", "admin"))
        .and(header("x-appwrite-organization", "team"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"$id":"project"})))
        .expect(1)
        .mount(&server)
        .await;
    let client = Client::new()
        .set_endpoint(&base)
        .set_project("console")
        .set_bearer("fixture");
    let project = Client::new()
        .set_endpoint(&base)
        .set_project("project")
        .set_bearer("fixture")
        .set_organization("team")
        .set_mode("admin");
    let scoped = Client::new()
        .set_endpoint(&base)
        .set_project("project")
        .set_key("fixture")
        .set_environment("qa");
    let a = Account::new(&client);
    let o = Organizations::new(&client);
    let p = Project::new(&project);
    let s = Storage::new(&scoped);
    let (user, orgs, proj, buckets) = tokio::try_join!(
        a.get(),
        o.list(None, None, None),
        p.get(),
        s.list_buckets(None, None, None)
    )
    .unwrap();
    assert_eq!(user.id, "caller");
    assert_eq!(orgs.teams[0].id, "team");
    assert_eq!(proj.id, "project");
    assert_eq!(buckets.buckets[0].id, "test");
    server.verify().await;
    println!("4 concurrent typed SDK calls passed");
}
