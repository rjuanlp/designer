// What both probes include. `gpui` is whichever library the probe is for.

#[allow(dead_code)]
#[path = "../../../designer/src/theme.rs"]
mod theme;
#[allow(dead_code)]
#[path = "../../../designer/src/text_field.rs"]
mod text_field;
#[path = "app.rs"]
mod app;

/// The little that the files of the application need from its texts.
mod strings {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[allow(dead_code)]
    pub enum Screen {
        Design,
        Animate,
        Preview,
    }

    impl Screen {
        #[allow(dead_code)]
        pub const ALL: [Self; 3] = [Self::Design, Self::Animate, Self::Preview];
    }

    pub fn mixed() -> &'static str {
        "Varios"
    }
}
