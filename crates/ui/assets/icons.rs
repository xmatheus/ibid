//! The 16 px outline icons of `design/telas/shell.js` (stroke 1.5, round caps), as SVG. The color
//! comes from the element (`.color(..)`), like `currentColor` in HTML.

use rune::Icon;

/// An SVG element with the stroke of `.ibid svg.ic` from `components.css`.
macro_rules! line {
    ($open:literal) => {
        concat!(
            $open,
            r#" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#
        )
    };
}

macro_rules! icon16 {
    ($name:ident, $id:literal, $($open:literal),+) => {
        pub static $name: Icon = Icon { name: $id, view: 16.0, body: concat!($(line!($open)),+) };
    };
}

icon16!(
    SEARCH,
    "ibid-search",
    r#"<circle cx="7" cy="7" r="4.5""#,
    r#"<path d="M10.5 10.5 14 14""#
);
icon16!(
    CHAT,
    "ibid-chat",
    r#"<path d="M2.5 3.5h11v7h-6l-3 2.5v-2.5h-2z""#
);
icon16!(
    INBOX,
    "ibid-inbox",
    r#"<path d="M2.5 9.5 4.5 3.5h7l2 6v3h-11zM2.5 9.5H6l.5 1.5h3l.5-1.5h3.5""#
);
icon16!(PLUS, "ibid-plus", r#"<path d="M8 3.5v9M3.5 8h9""#);
// The "more" button of each message: three dots.
icon16!(
    MORE,
    "ibid-more",
    r#"<path d="M3.5 8h.01M8 8h.01M12.5 8h.01""#
);
// «Ajustes»: a six-toothed gear with the hole in the middle.
icon16!(
    GEAR,
    "ibid-gear",
    r#"<path d="M6.50 3.65 L6.54 1.67 L9.46 1.67 L9.50 3.65 L11.02 4.53 L12.75 3.57 L14.22 6.10 L12.52 7.12 L12.52 8.88 L14.22 9.90 L12.75 12.43 L11.02 11.47 L9.50 12.35 L9.46 14.33 L6.54 14.33 L6.50 12.35 L4.98 11.47 L3.25 12.43 L1.78 9.90 L3.48 8.88 L3.48 7.12 L1.78 6.10 L3.25 3.57 L4.98 4.53z""#,
    r#"<circle cx="8" cy="8" r="1.75""#
);
icon16!(
    CLIP,
    "ibid-clip",
    r#"<path d="M13 7.5 8 12.5a3.2 3.2 0 0 1-4.5-4.5L9 2.5a2.1 2.1 0 0 1 3 3L6.5 11A1 1 0 0 1 5 9.5L9.5 5""#
);
// The attached image without a thumbnail, and the drop target (board 07).
icon16!(
    IMAGE,
    "ibid-image",
    r#"<rect x="2" y="3" width="12" height="10" rx="1.5""#,
    r#"<path d="m2.5 11 3.5-3.5 3 3 2-2 2.5 2.5""#
);
// The button that opens and closes the sidebar in the narrow window (boards 05 and 10).
icon16!(
    PANEL,
    "ibid-panel",
    r#"<rect x="2" y="3" width="12" height="10" rx="1.5""#,
    r#"<path d="M6 3v10""#
);
icon16!(
    CLOSE,
    "ibid-close",
    r#"<path d="M4.5 4.5l7 7M11.5 4.5l-7 7""#
);
icon16!(
    CHEVRON_DOWN,
    "ibid-chevron-down",
    r#"<path d="m4.5 6.5 3.5 3.5 3.5-3.5""#
);
icon16!(
    ARROW_DOWN,
    "ibid-arrow-down",
    r#"<path d="M8 3v10M4 9l4 4 4-4""#
);

// The bands and the status line (boards 04 and 07): warning and offline.
icon16!(
    WARN,
    "ibid-warn",
    r#"<path d="M8 2.5 14 13H2z""#,
    r#"<path d="M8 6.5v3M8 11.2v.1""#
);
icon16!(
    OFFLINE,
    "ibid-offline",
    r#"<path d="M2 6.5a9 9 0 0 1 12 0M4.5 9.2a5.2 5.2 0 0 1 7 0M8 12.2v.1M2.5 2.5l11 11""#
);

// The `#` and `@` list (board 07): book is a project with a GitHub repository, folder is a project
// created by hand.
icon16!(
    BOOK,
    "ibid-book",
    r#"<path d="M3.5 12V3.5a1 1 0 0 1 1-1h8v9h-8a1 1 0 0 0 0 2h8""#
);
icon16!(FOLDER, "ibid-folder", r#"<path d="M2 4h4l1.5 1.5H14v7H2z""#);
icon16!(
    PERSON,
    "ibid-person",
    r#"<circle cx="8" cy="5.5" r="2.5""#,
    r#"<path d="M3 13.5a5 5 0 0 1 10 0""#
);
icon16!(
    PULL,
    "ibid-pull",
    r#"<circle cx="4.5" cy="4" r="1.5""#,
    r#"<circle cx="4.5" cy="12" r="1.5""#,
    r#"<circle cx="11.5" cy="12" r="1.5""#,
    r#"<path d="M4.5 5.5v5M11.5 10.5V7a2 2 0 0 0-2-2H8""#
);
/// The open issue: the circle and the filled dot in the middle.
pub static ISSUE: Icon = Icon {
    name: "ibid-issue",
    view: 16.0,
    body: concat!(
        line!(r#"<circle cx="8" cy="8" r="5.5""#),
        r#"<circle cx="8" cy="8" r=".8" fill="currentColor"/>"#
    ),
};

/// `.spin` from `components.css`: ring of 12 with stroke 2 and a quarter open, turned by the
/// screen.
pub static SPIN: Icon = Icon {
    name: "ibid-spin",
    view: 12.0,
    body: r#"<path d="M6 1a5 5 0 1 0 5 5" fill="none" stroke="currentColor" stroke-width="2"/>"#,
};

/// The mark, without the dot: stem and ring in the text color.
pub static BRAND: Icon = Icon {
    name: "ibid-brand",
    view: 89.0,
    body: r#"<rect x="42" y="23" width="5" height="55" fill="currentColor"/><circle cx="44.5" cy="61" r="14.5" fill="none" stroke="currentColor" stroke-width="5"/>"#,
};

/// O ponto da marca, desenhado por cima de `BRAND` na cor principal.
pub static BRAND_DOT: Icon = Icon {
    name: "ibid-brand-dot",
    view: 89.0,
    body: r#"<circle cx="44.5" cy="14" r="4" fill="currentColor"/>"#,
};
// O ok de «Guardado agora» e o «atual» dos menus.
icon16!(CHECK, "ibid-check", r#"<path d="m3.5 8.5 3 3 6-7""#);
// The «Abrir ajustes» row of the model menu.
icon16!(ARROW, "ibid-arrow", r#"<path d="M4 8h8M9 5l3 3-3 3""#);
// «Copiar» de um bloco de comando: duas folhas.
icon16!(
    COPY,
    "ibid-copy",
    r#"<rect x="5.5" y="5.5" width="8" height="8" rx="1.5""#,
    r#"<path d="M10.5 5.5v-2a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2""#
);
