use domain::{Command, DomainError, Filter, List, MAX_TITLE_LEN, Todo, TodoId};

fn seeded(titles: &[&str]) -> List {
    let mut list = List::new();
    for title in titles {
        list.apply(Command::Add {
            title: (*title).to_string(),
        })
        .expect("seeded title is valid");
    }
    list
}

fn ids(list: &List) -> Vec<TodoId> {
    list.filtered(Filter::All).iter().map(|todo| todo.id).collect()
}

fn titles(list: &List) -> Vec<String> {
    list.filtered(Filter::All)
        .iter()
        .map(|todo| todo.title.clone())
        .collect()
}

#[test]
fn add_trims_the_title() {
    let mut list = List::new();
    list.apply(Command::Add {
        title: "  buy milk  ".to_string(),
    })
    .unwrap();
    assert_eq!(list.filtered(Filter::All)[0].title, "buy milk");
}

#[test]
fn add_rejects_an_empty_title() {
    let mut list = List::new();
    assert_eq!(
        list.apply(Command::Add { title: String::new() }),
        Err(DomainError::EmptyTitle)
    );
    assert!(list.filtered(Filter::All).is_empty());
}

#[test]
fn add_rejects_a_whitespace_only_title() {
    let mut list = List::new();
    assert_eq!(
        list.apply(Command::Add {
            title: "   ".to_string()
        }),
        Err(DomainError::EmptyTitle)
    );
    assert!(list.filtered(Filter::All).is_empty());
}

#[test]
fn add_rejects_a_title_over_the_limit() {
    let mut list = List::new();
    assert_eq!(
        list.apply(Command::Add {
            title: "a".repeat(MAX_TITLE_LEN + 1)
        }),
        Err(DomainError::TitleTooLong)
    );
    assert!(list.filtered(Filter::All).is_empty());

    list.apply(Command::Add {
        title: "a".repeat(MAX_TITLE_LEN),
    })
    .unwrap();
    assert_eq!(list.remaining(), 1);
}

#[test]
fn add_assigns_distinct_ids() {
    let list = seeded(&["one", "two"]);
    let ids = ids(&list);
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    assert_eq!(list.todo(ids[0]).unwrap().title, "one");
    assert!(list.todo(TodoId(9_999)).is_none());
}

#[test]
fn toggle_flips_one_todo() {
    let mut list = seeded(&["one", "two"]);
    let id = ids(&list)[0];

    list.apply(Command::Toggle { id }).unwrap();
    assert!(list.todo(id).unwrap().completed);
    assert_eq!(list.remaining(), 1);

    list.apply(Command::Toggle { id }).unwrap();
    assert!(!list.todo(id).unwrap().completed);
    assert_eq!(list.remaining(), 2);
}

#[test]
fn toggle_of_an_unknown_id_is_a_noop() {
    let mut list = seeded(&["one"]);
    assert_eq!(list.apply(Command::Toggle { id: TodoId(42) }), Ok(()));
    assert_eq!(titles(&list), vec!["one".to_string()]);
    assert_eq!(list.remaining(), 1);
}

#[test]
fn toggle_all_sets_every_todo() {
    let mut list = seeded(&["one", "two", "three"]);

    list.apply(Command::ToggleAll { completed: true }).unwrap();
    assert_eq!(list.remaining(), 0);
    assert!(list.filtered(Filter::All).iter().all(|todo| todo.completed));

    list.apply(Command::ToggleAll { completed: false }).unwrap();
    assert_eq!(list.remaining(), 3);
}

#[test]
fn update_renames_and_trims() {
    let mut list = seeded(&["one"]);
    let id = ids(&list)[0];

    list.apply(Command::Update {
        id,
        title: "  renamed  ".to_string(),
    })
    .unwrap();
    assert_eq!(list.todo(id).unwrap().title, "renamed");
}

#[test]
fn update_with_a_blank_title_deletes_the_todo() {
    let mut list = seeded(&["one", "two"]);
    let id = ids(&list)[0];

    list.apply(Command::Update {
        id,
        title: "   ".to_string(),
    })
    .unwrap();
    assert!(list.todo(id).is_none());
    assert_eq!(titles(&list), vec!["two".to_string()]);
}

#[test]
fn update_with_an_over_long_title_keeps_the_old_one() {
    let mut list = seeded(&["one"]);
    let id = ids(&list)[0];

    assert_eq!(
        list.apply(Command::Update {
            id,
            title: "a".repeat(MAX_TITLE_LEN + 1)
        }),
        Err(DomainError::TitleTooLong)
    );
    assert_eq!(list.todo(id).unwrap().title, "one");
}

#[test]
fn update_of_an_unknown_id_is_a_noop() {
    let mut list = seeded(&["one"]);
    assert_eq!(
        list.apply(Command::Update {
            id: TodoId(42),
            title: "x".to_string()
        }),
        Ok(())
    );
    assert_eq!(titles(&list), vec!["one".to_string()]);
}

#[test]
fn delete_removes_only_the_target() {
    let mut list = seeded(&["one", "two"]);
    let id = ids(&list)[0];

    list.apply(Command::Delete { id }).unwrap();
    assert_eq!(titles(&list), vec!["two".to_string()]);

    assert_eq!(list.apply(Command::Delete { id }), Ok(()));
    assert_eq!(titles(&list), vec!["two".to_string()]);
}

#[test]
fn clear_completed_keeps_the_active_todos() {
    let mut list = seeded(&["one", "two", "three"]);
    let all = ids(&list);

    list.apply(Command::Toggle { id: all[0] }).unwrap();
    list.apply(Command::Toggle { id: all[2] }).unwrap();
    list.apply(Command::ClearCompleted).unwrap();

    assert_eq!(titles(&list), vec!["two".to_string()]);
    assert_eq!(list.remaining(), 1);
}

#[test]
fn filters_split_the_list() {
    let mut list = seeded(&["one", "two", "three"]);
    let all = ids(&list);
    list.apply(Command::Toggle { id: all[1] }).unwrap();

    assert_eq!(list.filtered(Filter::All).len(), 3);
    assert_eq!(list.filtered(Filter::Active).len(), 2);
    assert_eq!(list.filtered(Filter::Completed).len(), 1);
    assert_eq!(list.filtered(Filter::Completed)[0].id, all[1]);
    assert!(list.filtered(Filter::Active).iter().all(|todo| !todo.completed));
}

#[test]
fn hydration_keeps_ids_and_continues_after_the_highest() {
    let mut list = List::from_todos(vec![
        Todo {
            id: TodoId(3),
            title: "three".to_string(),
            completed: true,
        },
        Todo {
            id: TodoId(7),
            title: "seven".to_string(),
            completed: false,
        },
    ]);

    assert_eq!(ids(&list), vec![TodoId(3), TodoId(7)]);

    list.apply(Command::Add {
        title: "next".to_string(),
    })
    .unwrap();

    assert_eq!(ids(&list), vec![TodoId(3), TodoId(7), TodoId(8)]);
}
