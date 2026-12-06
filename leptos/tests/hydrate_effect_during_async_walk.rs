//! An effect created during hydration must not run while the async hydration
//! walk is suspended at an await point. The server never runs effects, so a
//! branch that depends on effect-populated state is rendered with the initial
//! value, and the walk has to see that same value.
//!
//! Run the browser half with
//! `cargo test -p leptos --target wasm32-unknown-unknown --features hydrate --test hydrate_effect_during_async_walk`
//! and print the server HTML with
//! `cargo test -p leptos --features ssr --test hydrate_effect_during_async_walk -- --nocapture`.

use leptos::{either::Either, prelude::*};

fn app(flag: RwSignal<bool>) -> impl IntoView {
    // Stands for any effect that mirrors external state into a signal: a
    // feature flag read from local storage, a store filled from a resource.
    Effect::new(move |_| flag.set(true));

    view! {
        <div id="pending">
            {Suspend::new(async move {
                // Stands for a lazy chunk load or any awaited `Suspend`.
                leptos::task::tick().await;
                "loaded"
            })}
        </div>
        {move || {
            if flag.get() {
                Either::Left(view! { <p id="client">"client"</p> })
            } else {
                Either::Right(view! { <span id="server">"server"</span> })
            }
        }}
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "ssr"))]
#[tokio::test]
async fn print_server_html() {
    use futures::StreamExt;

    _ = any_spawner::Executor::init_tokio();
    let owner = Owner::new();
    owner.set();
    let flag = RwSignal::new(false);
    let html = app(flag)
        .to_html_stream_in_order()
        .collect::<String>()
        .await;
    println!("SERVER_HTML={html}");
    assert!(html.contains("id=\"server\""));
}

#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
mod browser {
    use super::app;
    use leptos::{mount::hydrate_from_async, prelude::*};
    use wasm_bindgen::{JsCast, JsValue, UnwrapThrowExt};
    use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
    use web_sys::HtmlElement;

    wasm_bindgen_test_configure!(run_in_browser);

    /// Output of `print_server_html`.
    const SERVER_HTML: &str =
        "<div id=\"pending\">loaded</div><span id=\"server\">server</span>";

    fn mount_point(ssr_html: &str) -> HtmlElement {
        let window = web_sys::window().unwrap_throw();
        for (name, value) in [
            ("__SERIALIZED_ERRORS", JsValue::from(js_sys::Array::new())),
            ("__INCOMPLETE_CHUNKS", JsValue::from(js_sys::Array::new())),
            ("__RESOLVED_RESOURCES", JsValue::from(js_sys::Object::new())),
        ] {
            js_sys::Reflect::set(&window, &JsValue::from_str(name), &value)
                .unwrap_throw();
        }
        let document = window.document().unwrap_throw();
        let root = document
            .create_element("div")
            .unwrap_throw()
            .dyn_into::<HtmlElement>()
            .unwrap_throw();
        root.set_inner_html(ssr_html);
        document
            .body()
            .unwrap_throw()
            .append_child(&root)
            .unwrap_throw();
        root
    }

    #[wasm_bindgen_test(async)]
    async fn effect_does_not_run_while_the_async_walk_is_suspended() {
        let root = mount_point(SERVER_HTML);
        let server_branch = root
            .query_selector("#server")
            .unwrap_throw()
            .expect("the server HTML holds the `false` branch");

        let flag = RwSignal::new(false);
        let mounted = hydrate_from_async(root.clone(), move || app(flag)).await;
        for _ in 0..4 {
            leptos::task::tick().await;
        }

        // The effect ran after hydration and the branch was swapped by a
        // normal rebuild: the server's `<span>` is gone and a real `<p>` is in
        // its place.
        assert!(flag.get_untracked());
        assert!(
            !server_branch.is_connected(),
            "the server branch was hydrated as the client branch instead of \
             being replaced"
        );
        let client = root
            .query_selector("#client")
            .unwrap_throw()
            .expect("the client branch is mounted after hydration");
        assert_eq!(client.tag_name(), "P");
        assert_eq!(client.text_content().as_deref(), Some("client"));

        drop(mounted);
        root.remove();
    }
}
