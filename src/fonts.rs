//! Fonts for egui. The wasm only contains the few emoji the interface uses; the full emoji
//! font (over half a megabyte compressed) is downloaded once a player name needs it.
use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

const MAIN_FONT: &[u8] = include_bytes!("../assets/font/FiraSans-Bold.ttf");
#[cfg(any(target_arch = "wasm32", test))]
const EMOJI_FONT: &[u8] = include_bytes!("../assets/font/NotoEmoji-UI.ttf");
#[cfg(not(any(target_arch = "wasm32", test)))]
const EMOJI_FONT: &[u8] = include_bytes!("../assets/font/NotoEmoji-Regular.ttf");

pub struct FontPlugin;

impl Plugin for FontPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FontAtlas>()
            .add_systems(Startup, configure_egui_fonts);
        #[cfg(target_arch = "wasm32")]
        app.add_systems(Update, full_emoji::load_when_needed);
    }
}

/// Marked as changed whenever the fonts are replaced, which empties egui's glyph atlas.
#[derive(Resource, Default)]
pub struct FontAtlas;

fn font_definitions(emoji: egui::FontData) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "main_font".to_owned(),
        egui::FontData::from_static(MAIN_FONT),
    );
    fonts.font_data.insert("noto_emoji".to_owned(), emoji);
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let names = fonts.families.entry(family).or_default();
        names.insert(0, "main_font".to_owned());
        names.insert(1, "noto_emoji".to_owned());
    }
    fonts
}

fn configure_egui_fonts(mut contexts: EguiContexts) {
    contexts
        .ctx_mut()
        .set_fonts(font_definitions(egui::FontData::from_static(EMOJI_FONT)));
}

#[cfg(target_arch = "wasm32")]
mod full_emoji {
    use super::*;
    use crate::player::PlayerList;
    use std::sync::{Arc, Mutex};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    const URL: &str = "./assets/font/NotoEmoji-Regular.ttf";
    const RETRY_SECONDS: f64 = 30.0;

    type Download = Arc<Mutex<Option<Result<Vec<u8>, JsValue>>>>;

    #[derive(Default)]
    pub enum State {
        #[default]
        NotNeeded,
        Loading(Download),
        Failed {
            retry_at: f64,
        },
        Done,
    }

    async fn fetch_font() -> Result<Vec<u8>, JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        let response: web_sys::Response = JsFuture::from(window.fetch_with_str(URL))
            .await?
            .dyn_into()?;
        if !response.ok() {
            return Err(response.status().into());
        }
        let buffer = JsFuture::from(response.array_buffer()?).await?;
        Ok(js_sys::Uint8Array::new(&buffer).to_vec())
    }

    pub fn load_when_needed(
        mut contexts: EguiContexts,
        player_list: Res<PlayerList>,
        time: Res<Time>,
        mut font_atlas: ResMut<FontAtlas>,
        mut state: Local<State>,
        mut frames: Local<u32>,
    ) {
        // The fonts from `configure_egui_fonts` apply from the next egui frame on.
        if *frames < 2 {
            *frames += 1;
            return;
        }
        let now = time.elapsed_seconds_f64();
        match &*state {
            State::Done => return,
            State::Failed { retry_at } if now < *retry_at => return,
            State::Loading(download) => {
                let result = download.lock().unwrap().take();
                match result {
                    None => {}
                    Some(Ok(bytes)) => {
                        contexts
                            .ctx_mut()
                            .set_fonts(font_definitions(egui::FontData::from_owned(bytes)));
                        font_atlas.set_changed();
                        *state = State::Done;
                    }
                    Some(Err(error)) => {
                        warn!("could not load the emoji font: {error:?}");
                        *state = State::Failed {
                            retry_at: now + RETRY_SECONDS,
                        };
                    }
                }
                return;
            }
            State::NotNeeded | State::Failed { .. } => {}
        }

        let font = egui::FontId::proportional(20.0);
        let missing = contexts.ctx_mut().fonts(|fonts| {
            player_list
                .players
                .iter()
                .flat_map(|player| player.name.chars())
                .any(|c| !c.is_ascii() && !fonts.has_glyph(&font, c))
        });
        if missing {
            let download = Download::default();
            *state = State::Loading(download.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let result = fetch_font().await;
                *download.lock().unwrap() = Some(result);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_fonts_cover_every_symbol_in_the_ui() {
        let ctx = egui::Context::default();
        ctx.set_fonts(font_definitions(egui::FontData::from_static(EMOJI_FONT)));
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let font = egui::FontId::proportional(20.0);
        let missing: String = include_str!("ui.rs")
            .chars()
            .filter(|c| !c.is_ascii())
            .filter(|c| !ctx.fonts(|fonts| fonts.has_glyph(&font, *c)))
            .collect();
        assert!(
            missing.is_empty(),
            "run scripts/subset-fonts.py, missing: {missing}"
        );
    }
}
