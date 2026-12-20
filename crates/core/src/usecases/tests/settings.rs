//! Settings: provider, model and guidance, kept through the `Store` port.

use super::*;
use crate::prompt::DEFAULT_GUIDANCE;
use crate::usecases::{
    GuidanceError, guidance, model, provider, reset_guidance, save_guidance, save_model,
    save_provider,
};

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
