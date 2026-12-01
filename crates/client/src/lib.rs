use std::cell::RefCell;

use domain::{Command, DomainError, Filter, List, Todo, TodoId};
use wasm_bindgen::JsCast;
use wasm_bindgen::convert::FromWasmAbi;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, Event, EventTarget, FocusEvent, Headers, HtmlInputElement, KeyboardEvent, MouseEvent, NodeList,
    Request, RequestInit, Response, Window,
};

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::new());
}

struct Ui {
    list: List,
    synced: List,
    filter: Filter,
    editing: Option<TodoId>,
}

impl Ui {
    fn new() -> Self {
        Self {
            list: List::new(),
            synced: List::new(),
            filter: Filter::All,
            editing: None,
        }
    }
}

struct View {
    all: Vec<Todo>,
    visible: Vec<Todo>,
    remaining: usize,
    filter: Filter,
    editing: Option<TodoId>,
}

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let (window, document) = browser()?;

    listen::<MouseEvent, _>(&document, "click", handle_click)?;
    listen::<MouseEvent, _>(&document, "dblclick", handle_dblclick)?;
    listen::<KeyboardEvent, _>(&document, "keydown", handle_keydown)?;
    listen::<FocusEvent, _>(&document, "focusout", handle_focusout)?;
    listen::<Event, _>(&window, "hashchange", |_| handle_hashchange())?;

    set_filter(filter_from_hash(&window.location().hash()?));
    render()?;
    spawn_local(load());

    Ok(())
}

fn handle_click(event: MouseEvent) -> Result<(), JsValue> {
    let Some(target) = action_target(event.target()) else {
        return Ok(());
    };
    let id = target.get_attribute("data-id").and_then(parse_id);
    let Some(action) = target.get_attribute("data-action") else {
        return Ok(());
    };

    let command = match action.as_str() {
        "toggle" => id.map(|id| Command::Toggle { id }),
        "delete" => id.map(|id| Command::Delete { id }),
        "toggle-all" => Some(Command::ToggleAll {
            completed: is_checked(event.target()),
        }),
        "clear-completed" => Some(Command::ClearCompleted),
        "edit" => {
            if let Some(id) = id {
                set_editing(Some(id));
                render()?;
            }
            return Ok(());
        }
        _ => None,
    };

    if let Some(command) = command {
        dispatch(command).map_err(domain_error)?;
        render()?;
    }
    Ok(())
}

fn handle_dblclick(event: MouseEvent) -> Result<(), JsValue> {
    let Some(target) = action_target(event.target()) else {
        return Ok(());
    };
    if target.get_attribute("data-action").as_deref() != Some("edit") {
        return Ok(());
    }
    if let Some(id) = target.get_attribute("data-id").and_then(parse_id) {
        set_editing(Some(id));
        render()?;
    }
    Ok(())
}

fn handle_keydown(event: KeyboardEvent) -> Result<(), JsValue> {
    let Some(input) = event
        .target()
        .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
    else {
        return Ok(());
    };
    if has_class(&input, "new-todo") {
        return add_todo(&input, &event);
    }
    if has_class(&input, "edit") {
        return edit_todo(&input, &event);
    }
    Ok(())
}

fn handle_focusout(event: FocusEvent) -> Result<(), JsValue> {
    let Some(input) = event
        .target()
        .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
    else {
        return Ok(());
    };
    if !has_class(&input, "edit") {
        return Ok(());
    }
    let Some(id) = input_id(&input) else {
        return Ok(());
    };
    if !UI.with(|ui| ui.borrow().editing == Some(id)) {
        return Ok(());
    }
    save_edit(&input, id)
}

fn handle_hashchange() -> Result<(), JsValue> {
    let (window, _) = browser()?;
    set_filter(filter_from_hash(&window.location().hash()?));
    render()
}

fn add_todo(input: &HtmlInputElement, event: &KeyboardEvent) -> Result<(), JsValue> {
    if event.key() != "Enter" {
        return Ok(());
    }
    match dispatch(Command::Add { title: input.value() }) {
        Ok(()) => {
            input.set_value("");
            render()
        }
        Err(DomainError::EmptyTitle) => {
            input.set_value("");
            Ok(())
        }
        Err(DomainError::TitleTooLong) => Ok(()),
    }
}

fn edit_todo(input: &HtmlInputElement, event: &KeyboardEvent) -> Result<(), JsValue> {
    match event.key().as_str() {
        "Enter" => {
            if let Some(id) = input_id(input) {
                save_edit(input, id)?;
            }
            Ok(())
        }
        "Escape" => {
            set_editing(None);
            render()
        }
        _ => Ok(()),
    }
}

fn save_edit(input: &HtmlInputElement, id: TodoId) -> Result<(), JsValue> {
    set_editing(None);
    match dispatch(Command::Update {
        id,
        title: input.value(),
    }) {
        Err(DomainError::TitleTooLong) => {
            set_editing(Some(id));
            Ok(())
        }
        Err(error) => Err(domain_error(error)),
        Ok(()) => render(),
    }
}

fn render() -> Result<(), JsValue> {
    let (_window, document) = browser()?;
    let view = snapshot();

    let has_todos = !view.all.is_empty();
    set_visibility(&element(&document, ".main")?, "main", has_todos);
    set_visibility(&element(&document, ".footer")?, "footer", has_todos);
    set_visibility(
        &element(&document, ".clear-completed")?,
        "clear-completed",
        view.all.len() > view.remaining,
    );

    if let Some(toggle_all) = document
        .query_selector("#toggle-all")?
        .and_then(|element| element.dyn_into::<HtmlInputElement>().ok())
    {
        toggle_all.set_checked(has_todos && view.remaining == 0);
    }

    let list = element(&document, ".todo-list")?;
    list.set_inner_html("");
    for todo in &view.visible {
        let item = row(&document, todo, view.editing == Some(todo.id))?;
        list.append_child(&item)?;
    }

    let count = element(&document, ".todo-count")?;
    let label = if view.remaining == 1 { "item" } else { "items" };
    count.set_inner_html(&format!("<strong>{}</strong> {} left", view.remaining, label));

    for link in filter_links(&document)? {
        if filter_from_hash(&link.get_attribute("href").unwrap_or_default()) == view.filter {
            link.set_class_name("selected");
        } else {
            link.remove_attribute("class")?;
        }
    }

    if let Some(id) = view.editing {
        focus_editor(&document, id)?;
    }

    Ok(())
}

fn row(document: &Document, todo: &Todo, editing: bool) -> Result<Element, JsValue> {
    let id = todo.id.0.to_string();
    let li = document.create_element("li")?;
    li.set_attribute("data-id", &id)?;
    let mut classes = Vec::new();
    if todo.completed {
        classes.push("completed");
    }
    if editing {
        classes.push("editing");
    }
    if !classes.is_empty() {
        li.set_class_name(&classes.join(" "));
    }

    let view = document.create_element("div")?;
    view.set_class_name("view");

    let toggle: HtmlInputElement = document.create_element("input")?.dyn_into()?;
    toggle.set_class_name("toggle");
    toggle.set_type("checkbox");
    toggle.set_checked(todo.completed);
    toggle.set_attribute("data-action", "toggle")?;
    toggle.set_attribute("data-id", &id)?;
    view.append_child(&toggle)?;

    let label = document.create_element("label")?;
    label.set_text_content(Some(&todo.title));
    label.set_attribute("data-action", "edit")?;
    label.set_attribute("data-id", &id)?;
    view.append_child(&label)?;

    let destroy = document.create_element("button")?;
    destroy.set_class_name("destroy");
    destroy.set_attribute("data-action", "delete")?;
    destroy.set_attribute("data-id", &id)?;
    view.append_child(&destroy)?;

    let edit: HtmlInputElement = document.create_element("input")?.dyn_into()?;
    edit.set_class_name("edit");
    edit.set_value(&todo.title);
    edit.set_attribute("data-id", &id)?;

    li.append_child(&view)?;
    li.append_child(&edit)?;
    Ok(li)
}

fn focus_editor(document: &Document, id: TodoId) -> Result<(), JsValue> {
    let selector = format!(".todo-list li[data-id=\"{}\"] .edit", id.0);
    let Some(input) = document
        .query_selector(&selector)?
        .and_then(|element| element.dyn_into::<HtmlInputElement>().ok())
    else {
        return Ok(());
    };
    input.focus()?;
    let end = input.value().encode_utf16().count() as u32;
    input.set_selection_start(Some(end))?;
    input.set_selection_end(Some(end))?;
    Ok(())
}

fn filter_links(document: &Document) -> Result<Vec<Element>, JsValue> {
    let nodes: NodeList = document.query_selector_all(".filters a")?;
    let mut links = Vec::new();
    for index in 0..nodes.length() {
        if let Some(node) = nodes.item(index)
            && let Ok(link) = node.dyn_into::<Element>()
        {
            links.push(link);
        }
    }
    Ok(links)
}

fn snapshot() -> View {
    UI.with(|ui| {
        let ui = ui.borrow();
        View {
            all: ui.list.filtered(Filter::All).into_iter().cloned().collect(),
            visible: ui.list.filtered(ui.filter).into_iter().cloned().collect(),
            remaining: ui.list.remaining(),
            filter: ui.filter,
            editing: ui.editing,
        }
    })
}

fn listen<E, F>(target: &EventTarget, event: &str, mut handler: F) -> Result<(), JsValue>
where
    E: JsCast + FromWasmAbi + 'static,
    F: FnMut(E) -> Result<(), JsValue> + 'static,
{
    let closure = Closure::<dyn FnMut(E)>::new(move |value: E| {
        if let Err(error) = handler(value) {
            web_sys::console::error_1(&error);
        }
    });
    target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref())?;
    closure.forget();
    Ok(())
}

fn browser() -> Result<(Window, Document), JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("missing window"))?;
    let document = window.document().ok_or_else(|| JsValue::from_str("missing document"))?;
    Ok((window, document))
}

fn element(document: &Document, selector: &str) -> Result<Element, JsValue> {
    document
        .query_selector(selector)?
        .ok_or_else(|| JsValue::from_str(&format!("missing element: {selector}")))
}

fn set_visibility(element: &Element, base: &str, visible: bool) {
    if visible {
        element.set_class_name(base);
    } else {
        element.set_class_name(&format!("{base} hidden"));
    }
}

fn action_target(target: Option<EventTarget>) -> Option<Element> {
    let element = target?.dyn_into::<Element>().ok()?;
    element.closest("[data-action]").ok().flatten()
}

fn is_checked(target: Option<EventTarget>) -> bool {
    target
        .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
        .is_some_and(|input| input.checked())
}

fn has_class(input: &HtmlInputElement, name: &str) -> bool {
    input.class_name().split_whitespace().any(|class| class == name)
}

fn input_id(input: &HtmlInputElement) -> Option<TodoId> {
    input.get_attribute("data-id").and_then(parse_id)
}

fn parse_id(value: String) -> Option<TodoId> {
    value.parse::<i64>().ok().map(TodoId)
}

fn filter_from_hash(hash: &str) -> Filter {
    match hash {
        "#/active" => Filter::Active,
        "#/completed" => Filter::Completed,
        _ => Filter::All,
    }
}

fn set_filter(filter: Filter) {
    UI.with(|ui| ui.borrow_mut().filter = filter);
}

fn set_editing(editing: Option<TodoId>) {
    UI.with(|ui| ui.borrow_mut().editing = editing);
}

fn dispatch(command: Command) -> Result<(), DomainError> {
    UI.with(|ui| ui.borrow_mut().list.apply(command.clone()))?;
    spawn_local(sync(command));

    Ok(())
}

fn domain_error(error: DomainError) -> JsValue {
    JsValue::from_str(&error.to_string())
}

async fn load() {
    match get_list().await {
        Ok(list) => adopt(list),
        Err(message) => show_error(&message),
    }
}

async fn sync(command: Command) {
    match send_command(&command).await {
        Ok(list) => adopt(list),
        Err(message) => {
            restore();
            show_error(&message);
        }
    }
}

fn adopt(list: List) {
    UI.with(|ui| {
        let mut ui = ui.borrow_mut();
        ui.synced = list.clone();
        ui.list = list;
    });
    redraw();
}

fn restore() {
    UI.with(|ui| {
        let mut ui = ui.borrow_mut();
        ui.list = ui.synced.clone();
    });
    redraw();
}

fn redraw() {
    if let Err(error) = render() {
        web_sys::console::error_1(&error);
    }
}

fn show_error(message: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.alert_with_message(message);
    }
}

async fn get_list() -> Result<List, String> {
    let response = fetch("/api/todos", None).await?;

    read_list(response).await
}

async fn send_command(command: &Command) -> Result<List, String> {
    let body = serde_json::to_string(command).map_err(|error| error.to_string())?;
    let response = fetch("/api/todos/commands", Some(body)).await?;

    read_list(response).await
}

async fn read_list(response: Response) -> Result<List, String> {
    let status = response.status();
    let text = JsFuture::from(response.text().map_err(js_error)?)
        .await
        .map_err(js_error)?
        .as_string()
        .ok_or_else(|| "the response body is not text".to_string())?;

    if !response.ok() {
        return Err(error_message(&text, status));
    }

    serde_json::from_str(&text).map_err(|error| format!("invalid list from the server: {error}"))
}

#[derive(serde::Deserialize)]
struct ApiError {
    message: String,
}

fn error_message(text: &str, status: u16) -> String {
    serde_json::from_str::<ApiError>(text)
        .map(|error| error.message)
        .unwrap_or_else(|_| format!("request failed with status {status}"))
}

async fn fetch(url: &str, body: Option<String>) -> Result<Response, String> {
    let window = web_sys::window().ok_or_else(|| "missing window".to_string())?;

    let promise = match body {
        Some(body) => {
            let headers = Headers::new().map_err(js_error)?;
            headers.set("content-type", "application/json").map_err(js_error)?;

            let init = RequestInit::new();
            init.set_method("POST");
            init.set_headers_headers(&headers);
            init.set_body(&JsValue::from_str(&body));

            let request = Request::new_with_str_and_init(url, &init).map_err(js_error)?;
            window.fetch_with_request(&request)
        }
        None => window.fetch_with_str(url),
    };

    JsFuture::from(promise)
        .await
        .map_err(js_error)?
        .dyn_into::<Response>()
        .map_err(|_| "fetch did not return a response".to_string())
}

fn js_error(error: JsValue) -> String {
    format!("{error:?}")
}
