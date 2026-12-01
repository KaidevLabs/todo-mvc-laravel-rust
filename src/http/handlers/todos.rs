use domain::{Command, Filter, List, Todo as DomainTodo, TodoId};
use laravel::db;
use laravel::model::row;
use laravel::prelude::*;

use crate::models::Todo;

pub async fn index() -> laravel::Result<Json<List>> {
    Ok(Json(load().await?))
}

pub async fn store(request: Request) -> laravel::Result<Json<List>> {
    let command = decode_command(&request)?;

    let list = db::transaction(async move |_| {
        let mut list = load().await?;
        list.apply(command).map_err(|error| laravel::Error::new(422, error))?;
        save(&list).await?;
        Ok(list)
    })
    .await?;

    Ok(Json(list))
}

fn decode_command(request: &Request) -> laravel::Result<Command> {
    let body = request.content().or_abort(400)?;

    serde_json::from_slice(&body[..]).map_err(|error| laravel::Error::new(422, error))
}

async fn load() -> laravel::Result<List> {
    let rows = Todo::query().order_by(Todo::id).get().await?;

    Ok(List::from_todos(
        rows.into_iter()
            .map(|row| DomainTodo {
                id: TodoId(row.id),
                title: row.title,
                completed: row.completed,
            })
            .collect(),
    ))
}

async fn save(list: &List) -> laravel::Result<()> {
    db::table("todos").delete().await?;

    let rows: Vec<_> = list
        .filtered(Filter::All)
        .into_iter()
        .map(|todo| {
            row!(Todo {
                id: todo.id.0,
                title: todo.title.clone(),
                completed: todo.completed,
            })
        })
        .collect();

    Todo::insert(rows).await?;

    Ok(())
}
