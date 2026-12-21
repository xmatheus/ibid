//! Settings: provider, model and guidance, kept through the `Store` port.

use super::*;
use crate::model::ClaimKind;
use crate::project_page::PageGroup;
use crate::prompt::DEFAULT_GUIDANCE;
use crate::usecases::{
    GuidanceError, collapsed_groups, guidance, model, provider, reset_guidance, save_collapsed,
    save_guidance, save_model, save_provider, save_sidebar_hidden, sidebar_hidden,
};
use crate::usecases::{PageOrder, page_order, save_page_order};

#[test]
fn unset_settings_read_none() {
    let (store, _) = setup();
    assert_eq!(block_on(provider(&store)), Ok(None));
    assert_eq!(block_on(model(&store)), Ok(None));
    assert_eq!(block_on(guidance(&store)), Ok(None));
}

#[test]
fn the_last_write_wins() {
    let (store, clock) = setup();
    block_on(save_provider(&store, &clock, "claude")).unwrap();
    block_on(save_model(&store, &clock, "sonnet")).unwrap();
    clock.advance(60);
    block_on(save_model(&store, &clock, "opus")).unwrap();
    block_on(save_guidance(
        &store,
        &clock,
        "Fale de migração, não é só ação.",
    ))
    .unwrap();
    clock.advance(60);
    block_on(save_guidance(&store, &clock, "Use termos de água viva.")).unwrap();
    assert_eq!(block_on(provider(&store)), Ok(Some("claude".into())));
    assert_eq!(block_on(model(&store)), Ok(Some("opus".into())));
    assert_eq!(
        block_on(guidance(&store)),
        Ok(Some("Use termos de água viva.".into()))
    );
}

#[test]
fn empty_guidance_is_refused_and_nothing_is_written() {
    let (store, clock) = setup();
    block_on(save_guidance(&store, &clock, "Fale de migração.")).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(save_guidance(&store, &clock, "  \n ")),
        Err(GuidanceError::Empty)
    );
    assert_eq!(
        block_on(guidance(&store)),
        Ok(Some("Fale de migração.".into()))
    );
}

#[test]
fn the_default_text_and_a_reset_read_back_as_the_default() {
    let (store, clock) = setup();
    block_on(save_guidance(&store, &clock, "Fale de migração.")).unwrap();
    clock.advance(60);
    block_on(save_guidance(
        &store,
        &clock,
        &format!("\n{DEFAULT_GUIDANCE}  "),
    ))
    .unwrap();
    assert_eq!(block_on(guidance(&store)), Ok(None));
    clock.advance(60);
    block_on(save_guidance(&store, &clock, "Fale de migração.")).unwrap();
    clock.advance(60);
    block_on(reset_guidance(&store, &clock)).unwrap();
    assert_eq!(block_on(guidance(&store)), Ok(None));
}

#[test]
fn every_group_starts_open_and_each_kind_is_remembered_on_its_own() {
    let (store, clock) = setup();
    assert_eq!(block_on(collapsed_groups(&store)), Ok(Vec::new()));
    let idea = PageGroup::Kind(ClaimKind::Idea);
    block_on(save_collapsed(&store, &clock, idea, true)).unwrap();
    block_on(save_collapsed(&store, &clock, PageGroup::Host, true)).unwrap();
    assert_eq!(
        block_on(collapsed_groups(&store)),
        Ok(vec![idea, PageGroup::Host])
    );
    clock.advance(60);
    block_on(save_collapsed(&store, &clock, PageGroup::Host, false)).unwrap();
    assert_eq!(block_on(collapsed_groups(&store)), Ok(vec![idea]));
    assert_eq!(PageGroup::ALL.len(), 6, "five kinds and the issues and PRs");
}

#[test]
fn the_sidebar_starts_shown_and_the_last_choice_wins() {
    let (store, clock) = setup();
    assert_eq!(block_on(sidebar_hidden(&store)), Ok(false));
    block_on(save_sidebar_hidden(&store, &clock, true)).unwrap();
    assert_eq!(block_on(sidebar_hidden(&store)), Ok(true));
    clock.advance(60);
    block_on(save_sidebar_hidden(&store, &clock, false)).unwrap();
    assert_eq!(block_on(sidebar_hidden(&store)), Ok(false));
}

#[test]
fn the_project_page_starts_by_kind_and_the_last_choice_wins() {
    let (store, clock) = setup();
    assert_eq!(block_on(page_order(&store)), Ok(PageOrder::ByKind));
    block_on(save_page_order(&store, &clock, PageOrder::ByDate)).unwrap();
    assert_eq!(block_on(page_order(&store)), Ok(PageOrder::ByDate));
    clock.advance(60);
    block_on(save_page_order(&store, &clock, PageOrder::ByKind)).unwrap();
    assert_eq!(block_on(page_order(&store)), Ok(PageOrder::ByKind));
}

#[test]
fn the_theme_follows_the_system_until_chosen_and_the_last_choice_wins() {
    use crate::usecases::{ThemeChoice, save_theme_choice, theme_choice};
    let (store, clock) = setup();
    assert_eq!(block_on(theme_choice(&store)), Ok(ThemeChoice::System));
    assert!(ThemeChoice::System.dark(true) && !ThemeChoice::System.dark(false));
    block_on(save_theme_choice(&store, &clock, ThemeChoice::Light)).unwrap();
    assert_eq!(block_on(theme_choice(&store)), Ok(ThemeChoice::Light));
    assert!(
        !ThemeChoice::Light.dark(true),
        "light even on a dark system"
    );
    clock.advance(60);
    block_on(save_theme_choice(&store, &clock, ThemeChoice::Dark)).unwrap();
    assert_eq!(block_on(theme_choice(&store)), Ok(ThemeChoice::Dark));
    assert!(ThemeChoice::Dark.dark(false), "dark even on a light system");
}

/// The settings keys only appear in `settings.rs`, outside tests, across the whole workspace.
#[test]
fn only_settings_rs_knows_the_keys() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    let mut dirs = vec![crates];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                if !["target", "tests", "testing"].contains(&name.as_str()) {
                    dirs.push(path);
                }
                continue;
            }
            let in_src = path.components().any(|c| c.as_os_str() == "src");
            if !in_src || !name.ends_with(".rs") || name == "tests.rs" || name == "settings.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
            for key in [
                "\"provider\"",
                "\"model\"",
                "\"default_prompt\"",
                "\"item_opening\"",
                "\"collapsed:",
                "\"sidebar_hidden\"",
                "\"content_width\"",
            ] {
                if code.contains(key) {
                    found.push(format!("{} {key}", path.display()));
                }
            }
        }
    }
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn an_item_opens_beside_until_the_person_chooses_a_page() {
    use crate::usecases::{ItemOpening, item_opening, save_item_opening};
    let (store, clock) = setup();
    assert_eq!(block_on(item_opening(&store)), Ok(ItemOpening::Beside));
    block_on(save_item_opening(&store, &clock, ItemOpening::Page)).unwrap();
    assert_eq!(block_on(item_opening(&store)), Ok(ItemOpening::Page));
    clock.advance(60);
    block_on(save_item_opening(&store, &clock, ItemOpening::Beside)).unwrap();
    assert_eq!(block_on(item_opening(&store)), Ok(ItemOpening::Beside));
    // A value this version does not know reads as the default.
    clock.advance(60);
    block_on(store.set_setting("item_opening", "janela", clock.now())).unwrap();
    assert_eq!(block_on(item_opening(&store)), Ok(ItemOpening::Beside));
}

#[test]
fn the_content_width_is_the_default_until_the_person_drags_it() {
    use crate::usecases::{content_width, save_content_width};
    let (store, clock) = setup();
    assert_eq!(block_on(content_width(&store)), Ok(None));
    block_on(save_content_width(&store, &clock, Some(832))).unwrap();
    assert_eq!(block_on(content_width(&store)), Ok(Some(832)));
    // Back to the default: a new row, nothing overwritten.
    clock.advance(60);
    block_on(save_content_width(&store, &clock, None)).unwrap();
    assert_eq!(block_on(content_width(&store)), Ok(None));
    // A value this version cannot read is the default.
    clock.advance(60);
    block_on(store.set_setting("content_width", "larga", clock.now())).unwrap();
    assert_eq!(block_on(content_width(&store)), Ok(None));
}

#[test]
fn the_last_custom_colour_applied_is_remembered_once_per_change() {
    use crate::model::{ProjectColor, Rgb};
    use crate::usecases::{last_custom_color, set_project_color};
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    assert_eq!(block_on(last_custom_color(&store)), Ok(None));
    block_on(set_project_color(&store, &clock, notas, ProjectColor::Teal)).unwrap();
    assert_eq!(
        block_on(last_custom_color(&store)),
        Ok(None),
        "a swatch is not one"
    );
    let made = Rgb::new(0x3A, 0x7B, 0xD5);
    block_on(set_project_color(
        &store,
        &clock,
        notas,
        ProjectColor::Custom(made),
    ))
    .unwrap();
    assert_eq!(block_on(last_custom_color(&store)), Ok(Some(made)));
    assert_eq!(store.setting_rows("last_custom_color"), 1);
    // The same colour again writes no second row.
    block_on(set_project_color(&store, &clock, notas, ProjectColor::Teal)).unwrap();
    block_on(set_project_color(
        &store,
        &clock,
        notas,
        ProjectColor::Custom(made),
    ))
    .unwrap();
    assert_eq!(store.setting_rows("last_custom_color"), 1);
}
