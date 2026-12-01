use laravel::prelude::*;
use laravel::view::Html;

pub async fn show() -> Html {
    Html::raw(include_str!("../../../resources/page.html"))
}
