use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
pub struct Todo {
    pub id: i64,
    pub title: String,
    pub completed: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(Todo)]
pub struct TodoFactory;

impl TodoFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Todo> {
        create!(Todo {
            title: fake.sentence(),
            completed: false,
        })
    }
}
