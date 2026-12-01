use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn an_empty_table_returns_an_empty_list(app: Application) {
    app.get("/api/todos")
        .await
        .assert_ok()
        .assert_json_path("next_id", 0)
        .assert_json_count_at("todos", 0);
}

#[laravel::test]
async fn an_added_todo_is_returned_and_survives_the_next_request(app: Application) {
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "  buy milk  " } }))
        .await
        .assert_ok()
        .assert_json_path("next_id", 1)
        .assert_json_path("todos.0.id", 1)
        .assert_json_path("todos.0.title", "buy milk")
        .assert_json_path("todos.0.completed", false);

    app.get("/api/todos")
        .await
        .assert_ok()
        .assert_json_count_at("todos", 1)
        .assert_json_path("todos.0.title", "buy milk");

    app.assert_database_count("todos", 1).await;
}

#[laravel::test]
async fn a_blank_title_is_rejected_and_nothing_is_persisted(app: Application) {
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "   " } }))
        .await
        .assert_unprocessable()
        .assert_json_path("message", "title cannot be empty");

    app.get("/api/todos").await.assert_ok().assert_json_count_at("todos", 0);

    app.assert_database_count("todos", 0).await;
}

#[laravel::test]
async fn toggle_flips_one_todo(app: Application) {
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "one" } }))
        .await
        .assert_ok();
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "two" } }))
        .await
        .assert_ok();

    app.post("/api/todos/commands")
        .json(json!({ "Toggle": { "id": 1 } }))
        .await
        .assert_ok()
        .assert_json_path("todos.0.completed", true)
        .assert_json_path("todos.1.completed", false);

    app.get("/api/todos")
        .await
        .assert_ok()
        .assert_json_path("todos.0.completed", true);
}

#[laravel::test]
async fn update_renames_and_trims(app: Application) {
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "one" } }))
        .await
        .assert_ok();

    app.post("/api/todos/commands")
        .json(json!({ "Update": { "id": 1, "title": "  renamed  " } }))
        .await
        .assert_ok()
        .assert_json_path("todos.0.title", "renamed");
}

#[laravel::test]
async fn update_with_a_blank_title_deletes_the_todo(app: Application) {
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "one" } }))
        .await
        .assert_ok();
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "two" } }))
        .await
        .assert_ok();

    app.post("/api/todos/commands")
        .json(json!({ "Update": { "id": 1, "title": "" } }))
        .await
        .assert_ok()
        .assert_json_count_at("todos", 1)
        .assert_json_path("todos.0.title", "two");

    app.assert_database_count("todos", 1).await;
}

#[laravel::test]
async fn delete_removes_only_the_target(app: Application) {
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "one" } }))
        .await
        .assert_ok();
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "two" } }))
        .await
        .assert_ok();

    app.post("/api/todos/commands")
        .json(json!({ "Delete": { "id": 1 } }))
        .await
        .assert_ok()
        .assert_json_count_at("todos", 1)
        .assert_json_path("todos.0.title", "two");
}

#[laravel::test]
async fn toggle_all_sets_every_todo(app: Application) {
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "one" } }))
        .await
        .assert_ok();
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "two" } }))
        .await
        .assert_ok();

    app.post("/api/todos/commands")
        .json(json!({ "ToggleAll": { "completed": true } }))
        .await
        .assert_ok()
        .assert_json_path("todos.0.completed", true)
        .assert_json_path("todos.1.completed", true);

    app.get("/api/todos")
        .await
        .assert_ok()
        .assert_json_path("todos.0.completed", true)
        .assert_json_path("todos.1.completed", true);
}

#[laravel::test]
async fn clear_completed_keeps_the_active_todos(app: Application) {
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "one" } }))
        .await
        .assert_ok();
    app.post("/api/todos/commands")
        .json(json!({ "Add": { "title": "two" } }))
        .await
        .assert_ok();
    app.post("/api/todos/commands")
        .json(json!({ "Toggle": { "id": 1 } }))
        .await
        .assert_ok();

    app.post("/api/todos/commands")
        .json(json!("ClearCompleted"))
        .await
        .assert_ok()
        .assert_json_count_at("todos", 1)
        .assert_json_path("todos.0.title", "two");
}
