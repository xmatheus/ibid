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
// «Pendências»: a list with its ticks.
icon16!(
    TODO,
    "ibid-todo",
    r#"<path d="m2.5 4.5 1 1 2-2M2.5 10.5l1 1 2-2M8 4.5h5.5M8 10.5h5.5""#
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
// «Abrir em página»: two diagonal arrows pointing out.
icon16!(
    EXPAND,
    "ibid-expand",
    r#"<path d="M9.5 2.5h4v4M13.5 2.5 9 7M6.5 13.5h-4v-4M2.5 13.5 7 9""#
);
// «Mostrar ao lado»: the same two arrows pointing in.
icon16!(
    COLLAPSE,
    "ibid-collapse",
    r#"<path d="M13.5 2.5 9 7M9 3.5V7h3.5M2.5 13.5 7 9M7 12.5V9H3.5""#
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
// The viewer's previous and next image (board chat/12).
icon16!(
    CHEVRON_LEFT,
    "ibid-chevron-left",
    r#"<path d="m9.5 4.5-3.5 3.5 3.5 3.5""#
);
icon16!(
    CHEVRON_RIGHT,
    "ibid-chevron-right",
    r#"<path d="m6.5 4.5 3.5 3.5-3.5 3.5""#
);
// «Procurar de novo»: an open circle ending in an arrow head.
icon16!(
    REFRESH,
    "ibid-refresh",
    r#"<path d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9""#,
    r#"<path d="M13.5 2.5v3h-3""#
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
/// The check of the chosen colour swatch (`.sw svg.ic`: stroke 2, drawn at 12).
pub static CHECK_SWATCH: Icon = Icon {
    name: "ibid-check-swatch",
    view: 16.0,
    body: r#"<path d="m3.5 8.5 3 3 6-7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
// The «Abrir ajustes» row of the model menu.
icon16!(ARROW, "ibid-arrow", r#"<path d="M4 8h8M9 5l3 3-3 3""#);
// «Voltar» on the item page: the arrow pointing back.
icon16!(
    ARROW_LEFT,
    "ibid-arrow-left",
    r#"<path d="M12 8H4M7 5 4 8l3 3""#
);
// «Excluir» and «Excluídos»: a bin.
icon16!(
    BIN,
    "ibid-bin",
    r#"<path d="M2.5 4.5h11M6.5 4.5v-2h3v2M4 4.5l.7 9h6.6l.7-9M6.75 7v4M9.25 7v4""#
);
// «Editar»: a pencil.
icon16!(
    PENCIL,
    "ibid-pencil",
    r#"<path d="M10.5 3 13 5.5 6 12.5H3.5V10z""#
);
// «Mover de projeto»: a folder with an arrow.
icon16!(
    FOLDER_MOVE,
    "ibid-folder-move",
    r#"<path d="M2 4h4l1.5 1.5H14v7H2z""#,
    r#"<path d="M6 9h4.5M9 7.5 10.5 9 9 10.5""#
);
// «Copiar» de um bloco de comando: duas folhas.
icon16!(
    COPY,
    "ibid-copy",
    r#"<rect x="5.5" y="5.5" width="8" height="8" rx="1.5""#,
    r#"<path d="M10.5 5.5v-2a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2""#
);

// The settings sections (boards `ajustes/01-02`): Modelo, Orientações and Dados; GitHub uses BOOK.
icon16!(
    CPU,
    "ibid-cpu",
    r#"<rect x="4" y="4" width="8" height="8" rx="1""#,
    r#"<path d="M6.5 1.5V4M9.5 1.5V4M6.5 12v2.5M9.5 12v2.5M1.5 6.5H4M1.5 9.5H4M12 6.5h2.5M12 9.5h2.5""#
);
icon16!(
    LINES,
    "ibid-lines",
    r#"<path d="M2.5 4h11M2.5 8h11M2.5 12h6.5""#
);
icon16!(
    DATABASE,
    "ibid-database",
    r#"<ellipse cx="8" cy="4" rx="5" ry="2""#,
    r#"<path d="M3 4v8c0 1.1 2.2 2 5 2s5-.9 5-2V4M3 8c0 1.1 2.2 2 5 2s5-.9 5-2""#
);
// Third-party marks, used only to name the model programs in settings (24×24 paths copied exactly
// as fetched). Filled, in the row's text colour, never the brand colour.
pub static CLAUDE: Icon = Icon {
    name: "ibid-mark-claude",
    view: 24.0,
    body: r#"<path d="m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z" fill="currentColor"/>"#,
};
pub static CURSOR: Icon = Icon {
    name: "ibid-mark-cursor",
    view: 24.0,
    body: r#"<path d="M11.503.131 1.891 5.678a.84.84 0 0 0-.42.726v11.188c0 .3.162.575.42.724l9.609 5.55a1 1 0 0 0 .998 0l9.61-5.55a.84.84 0 0 0 .42-.724V6.404a.84.84 0 0 0-.42-.726L12.497.131a1.01 1.01 0 0 0-.996 0M2.657 6.338h18.55c.263 0 .43.287.297.515L12.23 22.918c-.062.107-.229.064-.229-.06V12.335a.59.59 0 0 0-.295-.51l-9.11-5.257c-.109-.063-.064-.23.061-.23" fill="currentColor"/>"#,
};
pub static ANTIGRAVITY: Icon = Icon {
    name: "ibid-mark-antigravity",
    view: 24.0,
    body: r#"<path d="M21.751 22.607c1.34 1.005 3.35.335 1.508-1.508C17.73 15.74 18.904 1 12.037 1 5.17 1 6.342 15.74.815 21.1c-2.01 2.009.167 2.511 1.507 1.506 5.192-3.517 4.857-9.714 9.715-9.714 4.857 0 4.522 6.197 9.714 9.715z" fill="currentColor" fill-rule="evenodd"/>"#,
};
pub static OPENCODE: Icon = Icon {
    name: "ibid-mark-opencode",
    view: 24.0,
    body: r#"<path d="M22 24H2V0h20zM17 4.8H7v14.4h10z" fill="currentColor"/>"#,
};
// The project head (board `projeto/cabecalho`): open outside, unlink, and the colour entry.
icon16!(
    OUT,
    "ibid-out",
    r#"<path d="M6.5 3.5h-3v9h9v-3M9 2.5h4.5V7M13.5 2.5 8 8""#
);
icon16!(
    UNLINK,
    "ibid-unlink",
    r#"<path d="M7 4.5l1-1a2.5 2.5 0 0 1 3.5 3.5l-1 1M9 11.5l-1 1A2.5 2.5 0 0 1 4.5 9l1-1M2.5 2.5l11 11""#
);
/// «Trocar a cor»: a ring with the colour's dot.
pub static SWATCH: Icon = Icon {
    name: "ibid-swatch",
    view: 16.0,
    body: concat!(
        line!(r#"<circle cx="8" cy="8" r="5.5""#),
        r#"<circle cx="8" cy="8" r="2" fill="currentColor"/>"#
    ),
};
/// The GitHub mark (filled): what a repository chip and «Vincular repositório» belong to.
pub static GITHUB: Icon = Icon {
    name: "ibid-github",
    view: 16.0,
    body: r#"<path fill="currentColor" d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8z"/>"#,
};

// The kinds of item, on their tags: what tells them apart at a glance, without a colour of their
// own (colours in tags mean state).
icon16!(
    KIND_DECISION,
    "ibid-kind-decision",
    r#"<path d="M3.5 14.5v-12""#,
    r#"<path d="M3.5 2.5h9l-2 3 2 3h-9""#
);
icon16!(
    KIND_TASK,
    "ibid-kind-task",
    r#"<rect x="2.5" y="2.5" width="11" height="11" rx="2""#
);
icon16!(
    KIND_QUESTION,
    "ibid-kind-question",
    r#"<circle cx="8" cy="8" r="6""#,
    r#"<path d="M6.2 6.3a1.9 1.9 0 0 1 3.6.7c0 1.2-1.8 1.5-1.8 2.7""#,
    r#"<path d="M8 11.5v.01""#
);
icon16!(
    KIND_FACT,
    "ibid-kind-fact",
    r#"<path d="M4 1.5h5.5L12 4v10.5H4z""#,
    r#"<path d="M6 8h4M6 10.5h4""#
);
icon16!(
    KIND_IDEA,
    "ibid-kind-idea",
    r#"<path d="M6 12.5h4M6.5 14.5h3""#,
    r#"<path d="M8 1.5a4.5 4.5 0 0 0-2.5 8.2V11h5V9.7A4.5 4.5 0 0 0 8 1.5z""#
);
