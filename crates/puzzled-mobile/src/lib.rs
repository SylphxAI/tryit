//! Tryit's native offline practice experience. Ranked daily play remains owned by the API.
mod api;
mod boards;
mod identity;
mod native;
mod practice;
mod view;

pub use view::app;

pub fn config() -> keel::app::AppConfig {
    keel::app::AppConfig {
        title: "Tryit".into(),
        width: 390,
        height: 844,
        ..Default::default()
    }
}

// Only the two Keel-generated export attributes need a lint exception. No raw
// pointers, custom JNI, or handwritten ABI calls are needed in Tryit's code.
#[cfg(all(feature = "window", any(target_os = "ios", target_os = "android")))]
#[allow(unsafe_code)]
mod entry {
    keel::mobile_entry!(
        {
            super::native::install_host();
            super::app()
        },
        config = super::config()
    );
}
