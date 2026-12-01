use laravel::testing::prelude::*;

#[laravel::test]
async fn the_welcome_page_renders(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see("class=\"todoapp\"")
        .assert_see("/wasm/client.js")
        .assert_see("/css/todomvc.css");
}
