//! The smallest Leptos client: an empty view mounted on `<body>`. `just wasm` builds it in release
//! for `wasm32` and prints its size, the floor every surface's bundle starts from (Plan 6, T5).

fn main() {
    leptos::mount::mount_to_body(|| ());
}
