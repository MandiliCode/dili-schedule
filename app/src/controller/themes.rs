//! Themes, Windows accent colour, custom `.toml` themes, live Theme Editor drawer,
//! Konami code Easter egg (Retro Pixel), and Windows 11 custom title bar actions.

use dili_storage::{CustomTheme, LoadedTheme, ThemeBase, ThemeStyle, ThemeTokens};

use super::*;
use crate::colors::{Rgb, contrast, nudge_contrast};
use crate::themes::{ResolvedTheme, default_palette, resolve_from_tokens, resolve_theme};
use crate::{CustomThemeView, ThemeEditor, ThemeState, ThemeStyleChoice, WindowState};

/// Live draft while the right-side Theme Editor drawer is open.
#[derive(Debug, Clone)]
pub(super) struct ThemeEditorDraft {
    pub editing_slug: Option<String>,
    pub name: String,
    pub base_dark: bool,
    pub selected_token: usize, // 0 bg, 1 sidebar, 2 surface, 3 text, 4 accent, 5 now
    pub colors: [Rgb; 6],
    /// Remembered `(hue, sat, lit)` per token so sweeping `L` to 0/100 or `S` to 0 doesn't
    /// destroy the user's chosen hue/saturation when they nudge it back.
    pub hsl: [(u16, u8, u8); 6],
    pub extra: ThemeTokens,
    pub original: Option<CustomTheme>,
}

impl ThemeEditorDraft {
    fn from_resolved(name: String, resolved: &ResolvedTheme) -> Self {
        let colors = [
            resolved.bg.to_rgb(),
            resolved.sidebar.to_rgb(),
            resolved.surface.to_rgb(),
            resolved.text.to_rgb(),
            resolved.accent.to_rgb(),
            resolved.now.to_rgb(),
        ];
        Self {
            editing_slug: None,
            name,
            base_dark: resolved.dark,
            selected_token: 0,
            colors,
            hsl: colors.map(Rgb::to_hsl),
            extra: ThemeTokens::default(),
            original: None,
        }
    }

    fn from_loaded(loaded: &LoadedTheme, prefer_dark: bool) -> Self {
        let base_dark = loaded.theme.resolves_dark(prefer_dark);
        let tokens = loaded.theme.tokens_for(base_dark);
        let resolved = resolve_from_tokens(base_dark, &tokens);
        let colors = [
            resolved.bg.to_rgb(),
            resolved.sidebar.to_rgb(),
            resolved.surface.to_rgb(),
            resolved.text.to_rgb(),
            resolved.accent.to_rgb(),
            resolved.now.to_rgb(),
        ];
        Self {
            editing_slug: Some(loaded.slug.clone()),
            name: loaded.theme.name.clone(),
            base_dark,
            selected_token: 0,
            colors,
            hsl: colors.map(Rgb::to_hsl),
            extra: tokens,
            original: Some(loaded.theme.clone()),
        }
    }

    /// Updates a token from an external RGB (hex edit, swatch, reset, fix-contrast), keeping the
    /// previous hue/saturation if the new RGB is achromatic so sliders don't snap unexpectedly.
    fn set_token_rgb(&mut self, idx: usize, rgb: Rgb) {
        self.colors[idx] = rgb;
        let (prev_h, prev_s, _) = self.hsl[idx];
        let (h, s, l) = rgb.to_hsl();
        let kept_s = if l == 0 || l == 100 { prev_s } else { s };
        let kept_h = if l == 0 || l == 100 || s == 0 { prev_h } else { h };
        self.hsl[idx] = (kept_h, kept_s, l);
    }

    fn to_tokens(&self) -> ThemeTokens {
        let mut t = self.extra.clone();
        t.bg = Some(self.colors[0].to_hex());
        t.sidebar = Some(self.colors[1].to_hex());
        t.surface = Some(self.colors[2].to_hex());
        t.text = Some(self.colors[3].to_hex());
        t.accent = Some(self.colors[4].to_hex());
        t.now = Some(self.colors[5].to_hex());
        t
    }

    fn to_custom_theme(&self, name: String) -> CustomTheme {
        CustomTheme {
            name,
            base: if self.base_dark { ThemeBase::Dark } else { ThemeBase::Light },
            colors: self.to_tokens(),
            light: None,
            dark: None,
        }
    }

    fn resolved(&self) -> ResolvedTheme {
        resolve_from_tokens(self.base_dark, &self.to_tokens())
    }
}

fn style_to_choice(style: ThemeStyle) -> ThemeStyleChoice {
    match style {
        ThemeStyle::Default => ThemeStyleChoice::Default,
        ThemeStyle::Mica => ThemeStyleChoice::Mica,
        ThemeStyle::Oled => ThemeStyleChoice::Oled,
        ThemeStyle::HighContrast => ThemeStyleChoice::HighContrast,
        ThemeStyle::Retro => ThemeStyleChoice::Retro,
        ThemeStyle::Custom => ThemeStyleChoice::Custom,
    }
}

fn choice_to_style(choice: ThemeStyleChoice) -> ThemeStyle {
    match choice {
        ThemeStyleChoice::Default => ThemeStyle::Default,
        ThemeStyleChoice::Mica => ThemeStyle::Mica,
        ThemeStyleChoice::Oled => ThemeStyle::Oled,
        ThemeStyleChoice::HighContrast => ThemeStyle::HighContrast,
        ThemeStyleChoice::Retro => ThemeStyle::Retro,
        ThemeStyleChoice::Custom => ThemeStyle::Custom,
    }
}

impl Controller {
    /// Connects theme picker, Konami code, Theme Editor drawer, and custom title bar callbacks.
    pub(super) fn wire_themes(self: &Rc<Self>, ui: &AppWindow) {
        let theme = ui.global::<Theme>();
        let ts = ui.global::<ThemeState>();
        let te = ui.global::<ThemeEditor>();
        let ws = ui.global::<WindowState>();

        ws.set_custom_chrome(cfg!(windows));

        macro_rules! on {
            ($global:ident . $setter:ident, |$c:ident $(, $arg:ident)*| $body:expr) => {{
                let $c = Rc::clone(self);
                $global.$setter(move |$($arg),*| $body);
            }};
        }

        on!(theme.on_system_changed, |c| c.apply_active_theme());

        on!(ts.on_set_style, |c, choice| {
            let style = choice_to_style(choice);
            let first_slug = c.custom_themes.borrow().first().map(|t| t.slug.clone());
            c.update_settings(|s| {
                s.theme_style = style;
                if style == ThemeStyle::Custom && s.custom_theme.is_none() {
                    s.custom_theme = first_slug;
                }
            });
        });

        on!(ts.on_select_custom, |c, slug| {
            let slug = slug.to_string();
            c.update_settings(|s| {
                s.theme_style = ThemeStyle::Custom;
                s.custom_theme = Some(slug);
            });
        });

        on!(ts.on_set_windows_accent, |c, on| {
            c.update_settings(|s| s.use_windows_accent = on);
        });

        on!(ts.on_preview_mica_transparency, |c, v| {
            c.mica_preview.set(Some(v.clamp(0, 100) as u8));
            c.apply_active_theme();
        });

        on!(ts.on_set_mica_transparency, |c, v| {
            c.mica_preview.set(None);
            let v = v.clamp(0, 100) as u8;
            c.update_settings(|s| s.mica_transparency = v);
        });

        on!(ts.on_open_color_settings, |c| {
            c.not_opened(Some("ms-settings:colors".into()), opener::open("ms-settings:colors"));
        });

        on!(ts.on_open_themes_folder, |c| c.open_themes_folder());
        on!(ts.on_konami_key, |c, key| c.on_konami_key(&key));

        // Live Theme Editor drawer
        on!(te.on_open_new, |c| c.open_theme_editor(None));
        on!(te.on_open_edit, |c, slug| c.open_theme_editor(Some(slug.to_string())));
        on!(te.on_duplicate, |c| c.duplicate_theme_draft());
        on!(te.on_delete_current, |c| c.delete_theme_draft());
        on!(te.on_select_token, |c, idx| {
            if let Some(d) = c.theme_draft.borrow_mut().as_mut() {
                d.selected_token = (idx.max(0) as usize).min(5);
            }
            c.sync_theme_editor(true);
        });
        on!(te.on_set_hsl, |c, h, s, l| {
            let h = h.rem_euclid(360) as u16;
            let s = s.clamp(0, 100) as u8;
            let l = l.clamp(0, 100) as u8;
            let rgb = Rgb::from_hsl(h, s, l);
            if let Some(d) = c.theme_draft.borrow_mut().as_mut() {
                let idx = d.selected_token;
                d.hsl[idx] = (h, s, l);
                d.colors[idx] = rgb;
            }
            c.sync_theme_editor(true);
            c.apply_active_theme();
        });
        on!(te.on_hex_edited, |c, hex| {
            if let Some(rgba) = Rgb::parse_hex(&hex) {
                if let Some(d) = c.theme_draft.borrow_mut().as_mut() {
                    let idx = d.selected_token;
                    d.set_token_rgb(idx, rgba.to_rgb());
                }
                c.sync_theme_editor(false);
                c.apply_active_theme();
            }
        });
        on!(te.on_pick_swatch, |c, hex| {
            if let Some(rgba) = Rgb::parse_hex(&hex) {
                if let Some(d) = c.theme_draft.borrow_mut().as_mut() {
                    let idx = d.selected_token;
                    let rgb = rgba.to_rgb();
                    d.colors[idx] = rgb;
                    d.hsl[idx] = rgb.to_hsl();
                }
                c.sync_theme_editor(true);
                c.apply_active_theme();
            }
        });
        on!(te.on_set_base_dark, |c, dark| {
            if let Some(d) = c.theme_draft.borrow_mut().as_mut()
                && d.base_dark != dark
            {
                d.base_dark = dark;
                let base = default_palette(dark);
                // Keep the user's chosen accent & now colours while switching base surfaces & text.
                for (i, c) in [base.bg, base.sidebar, base.surface, base.text].into_iter().enumerate() {
                    let rgb = c.to_rgb();
                    d.colors[i] = rgb;
                    d.hsl[i] = rgb.to_hsl();
                }
            }
            c.sync_theme_editor(true);
            c.apply_active_theme();
        });
        on!(te.on_fix_contrast, |c| {
            if let Some(d) = c.theme_draft.borrow_mut().as_mut() {
                let fixed = nudge_contrast(d.colors[3], d.colors[2], 4.5);
                d.set_token_rgb(3, fixed);
            }
            c.sync_theme_editor(true);
            c.apply_active_theme();
        });
        on!(te.on_reset, |c| {
            let prefer_dark = c.ui.upgrade().is_some_and(|ui| ui.global::<Theme>().get_dark());
            if let Some(d) = c.theme_draft.borrow_mut().as_mut() {
                let r = if let Some(orig) = &d.original {
                    let dark = orig.resolves_dark(prefer_dark);
                    let tokens = orig.tokens_for(dark);
                    d.base_dark = dark;
                    resolve_from_tokens(dark, &tokens)
                } else {
                    default_palette(d.base_dark)
                };
                d.colors = [
                    r.bg.to_rgb(),
                    r.sidebar.to_rgb(),
                    r.surface.to_rgb(),
                    r.text.to_rgb(),
                    r.accent.to_rgb(),
                    r.now.to_rgb(),
                ];
                d.hsl = d.colors.map(Rgb::to_hsl);
            }
            c.sync_theme_editor(true);
            c.apply_active_theme();
        });
        on!(te.on_save, |c| c.save_theme_draft());
        on!(te.on_close, |c| c.close_theme_editor());
        on!(te.on_open_folder, |c| c.open_themes_folder());

        // Custom Windows 11 title bar buttons
        on!(ws.on_minimize, |c| {
            c.with_ui(|ui| system::minimize(ui.window()));
        });
        on!(ws.on_toggle_maximize, |c| {
            c.with_ui(|ui| system::toggle_maximized(ui.window()));
            c.sync_window_state();
        });
        on!(ws.on_close_window, |c| {
            if c.close_requested() == CloseRequestResponse::HideWindow {
                c.with_ui(|ui| {
                    let _ = ui.hide();
                });
            }
        });
    }

    /// Loads custom `.toml` themes from `<data-dir>/themes/` and updates the cache.
    pub(super) fn load_custom_themes(&self) {
        let (themes, stamp) = {
            let st = self.state.borrow();
            (st.store.load_themes(), st.store.themes_stamp())
        };
        *self.custom_themes.borrow_mut() = themes;
        self.themes_stamp.set(stamp);
    }

    /// Automatically reloads `<data-dir>/themes/*.toml` when hand-edited outside the app.
    pub(super) fn reload_themes_if_changed(&self) {
        if self.theme_draft.borrow().is_some() {
            return;
        }
        let stamp = self.state.borrow().store.themes_stamp();
        if stamp != self.themes_stamp.get() {
            self.load_custom_themes();
            self.apply_active_theme();
        }
    }

    fn open_themes_folder(&self) {
        let dir = self.state.borrow().store.themes_dir();
        let _ = std::fs::create_dir_all(&dir);
        self.not_opened(None, system::open_folder(&dir));
    }

    /// Konami code (`↑ ↑ ↓ ↓ ← → ← → B A`): permanently unlocks Retro Pixel and switches to it.
    fn on_konami_key(&self, key: &str) {
        if !self.konami.borrow_mut().push(key) {
            return;
        }
        self.update_settings(|s| {
            s.retro_unlocked = true;
            s.theme_style = ThemeStyle::Retro;
        });
        self.play_effect(Effect::Save);
        self.show_toast(ToastKind::RetroUnlocked, "", false);
    }

    /// Opens the live Theme Editor drawer (for a new theme or editing an existing slug).
    pub fn open_theme_editor(&self, slug: Option<String>) {
        self.load_custom_themes();
        let prefer_dark = self.ui.upgrade().is_some_and(|ui| ui.global::<Theme>().get_dark());
        let draft = match slug {
            Some(slug) => {
                let loaded = self.custom_themes.borrow().iter().find(|t| t.slug == slug).cloned();
                match loaded {
                    Some(l) => ThemeEditorDraft::from_loaded(&l, prefer_dark),
                    None => ThemeEditorDraft::from_resolved(String::new(), &self.current_resolved_theme()),
                }
            }
            None => ThemeEditorDraft::from_resolved(String::new(), &self.current_resolved_theme()),
        };
        let name = draft.name.clone();
        *self.theme_draft.borrow_mut() = Some(draft);
        self.with_ui(|ui| {
            ui.global::<App>().set_settings_open(false);
            let te = ui.global::<ThemeEditor>();
            te.set_name(name.into());
            te.set_open(true);
        });
        self.sync_theme_editor(true);
        self.apply_active_theme();
    }

    fn duplicate_theme_draft(&self) {
        let new_name = {
            let mut draft = self.theme_draft.borrow_mut();
            let Some(d) = draft.as_mut() else { return };
            let typed =
                self.ui.upgrade().map(|ui| ui.global::<ThemeEditor>().get_name().to_string()).unwrap_or_default();
            let base = if typed.trim().is_empty() { d.name.trim() } else { typed.trim() };
            let copy = if base.is_empty() { "My Theme".into() } else { format!("{base} Copy") };
            d.editing_slug = None;
            d.original = None;
            d.name = copy.clone();
            copy
        };
        self.with_ui(|ui| ui.global::<ThemeEditor>().set_name(new_name.into()));
        self.sync_theme_editor(true);
    }

    fn delete_theme_draft(&self) {
        let (slug, name) = {
            let draft = self.theme_draft.borrow();
            let Some(d) = draft.as_ref() else { return };
            let Some(slug) = d.editing_slug.clone() else { return };
            (slug, d.name.clone())
        };
        let result = self.state.borrow().store.delete_theme(&slug);
        if let Err(e) = result {
            self.warn(Some(Warning::Other(e.to_string())));
            return;
        }
        *self.theme_draft.borrow_mut() = None;
        self.with_ui(|ui| ui.global::<ThemeEditor>().set_open(false));
        self.load_custom_themes();
        let was_active = self.state.borrow().settings.custom_theme.as_deref() == Some(slug.as_str());
        if was_active {
            self.update_settings(|s| {
                s.custom_theme = None;
                if s.theme_style == ThemeStyle::Custom {
                    s.theme_style = ThemeStyle::Default;
                }
            });
        } else {
            self.apply_active_theme();
        }
        self.play_effect(Effect::Delete);
        self.show_toast(ToastKind::ThemeDeleted, &name, false);
    }

    fn save_theme_draft(&self) {
        let typed = self.ui.upgrade().map(|ui| ui.global::<ThemeEditor>().get_name().to_string()).unwrap_or_default();
        let name = if typed.trim().is_empty() { "My Theme".to_owned() } else { typed.trim().to_owned() };
        let (slug_opt, custom) = {
            let draft = self.theme_draft.borrow();
            let Some(d) = draft.as_ref() else { return };
            (d.editing_slug.clone(), d.to_custom_theme(name.clone()))
        };
        let slug_target = match slug_opt {
            Some(existing) => existing,
            None => {
                let base = dili_storage::slugify(&name);
                let existing = self.custom_themes.borrow();
                let mut candidate = base.clone();
                let mut n = 2u32;
                while existing.iter().any(|t| t.slug == candidate) {
                    candidate = format!("{base}-{n}");
                    n += 1;
                }
                candidate
            }
        };
        let saved = self.state.borrow().store.save_theme(&slug_target, &custom);
        let slug = match saved {
            Ok(slug) => slug,
            Err(e) => {
                self.warn(Some(Warning::Other(e.to_string())));
                return;
            }
        };
        *self.theme_draft.borrow_mut() = None;
        self.with_ui(|ui| ui.global::<ThemeEditor>().set_open(false));
        self.load_custom_themes();
        self.update_settings(|s| {
            s.theme_style = ThemeStyle::Custom;
            s.custom_theme = Some(slug);
        });
        self.play_effect(Effect::Save);
        self.show_toast(ToastKind::ThemeSaved, &name, false);
    }

    fn close_theme_editor(&self) {
        *self.theme_draft.borrow_mut() = None;
        self.with_ui(|ui| ui.global::<ThemeEditor>().set_open(false));
        self.apply_active_theme();
    }

    fn sync_theme_editor(&self, update_hex: bool) {
        let draft = self.theme_draft.borrow();
        let Some(d) = draft.as_ref() else { return };
        let active = d.colors[d.selected_token];
        let (h, s, l) = d.hsl[d.selected_token];
        let hue_color = Rgb::from_hsl(h, 100, l.clamp(20, 80));
        let mid_color = Rgb::from_hsl(h, s, 50);
        let ratio = contrast(d.colors[3], d.colors[2]);
        let ratio_str = format!("{ratio:.1}:1");
        let low = ratio < 4.5;
        let slug = d.editing_slug.as_deref().unwrap_or("");
        self.with_ui(|ui| {
            let te = ui.global::<ThemeEditor>();
            te.set_editing_slug(slug.into());
            te.set_base_dark(d.base_dark);
            te.set_selected_token(d.selected_token as i32);
            te.set_bg(d.colors[0].to_slint());
            te.set_sidebar(d.colors[1].to_slint());
            te.set_surface(d.colors[2].to_slint());
            te.set_text(d.colors[3].to_slint());
            te.set_accent(d.colors[4].to_slint());
            te.set_now(d.colors[5].to_slint());
            te.set_hue(i32::from(h));
            te.set_sat(i32::from(s));
            te.set_lit(i32::from(l));
            te.set_hue_color(hue_color.to_slint());
            te.set_mid_color(mid_color.to_slint());
            if update_hex {
                te.set_hex(active.to_hex().into());
            }
            te.set_contrast_text(ratio_str.into());
            te.set_low_contrast(low);
        });
    }

    fn current_resolved_theme(&self) -> ResolvedTheme {
        let system_dark = self.ui.upgrade().is_some_and(|ui| ui.global::<Theme>().get_system_dark());
        let system_hc = self.dev_sim_hc.get() || dili_platform::high_contrast_enabled();
        let win_accent =
            if self.dev_sim_accent.get() { Some((0x00, 0x67, 0xC0)) } else { dili_platform::windows_accent_color() };
        let st = self.state.borrow();
        let themes = self.custom_themes.borrow();
        let custom = st
            .settings
            .custom_theme
            .as_deref()
            .and_then(|slug| themes.iter().find(|t| t.slug == slug))
            .map(|l| &l.theme);
        let mica_transparency = self.mica_preview.get().unwrap_or(st.settings.mica_transparency);
        resolve_theme(
            st.settings.theme_style,
            st.settings.theme,
            system_dark,
            system_hc,
            win_accent,
            st.settings.use_windows_accent,
            mica_transparency,
            custom,
        )
    }

    /// Resolves and applies the active theme (or live Theme Editor draft) to Slint + Windows DWM.
    pub fn apply_active_theme(&self) {
        let lang = self.language();
        let system_dark = self.ui.upgrade().is_some_and(|ui| ui.global::<Theme>().get_system_dark());
        let system_hc = self.dev_sim_hc.get() || dili_platform::high_contrast_enabled();
        let win_accent =
            if self.dev_sim_accent.get() { Some((0x00, 0x67, 0xC0)) } else { dili_platform::windows_accent_color() };

        let resolved = match self.theme_draft.borrow().as_ref() {
            Some(draft) => draft.resolved(),
            None => self.current_resolved_theme(),
        };

        let (style, mode, active_custom, use_win_accent, mica_transparency, retro_unlocked) = {
            let st = self.state.borrow();
            (
                st.settings.theme_style,
                st.settings.theme,
                st.settings.custom_theme.clone().unwrap_or_default(),
                st.settings.use_windows_accent,
                self.mica_preview.get().unwrap_or(st.settings.mica_transparency),
                st.settings.retro_unlocked,
            )
        };
        let win_transparency = dili_platform::transparency_enabled();

        let custom_views: Vec<CustomThemeView> = self
            .custom_themes
            .borrow()
            .iter()
            .map(|loaded| {
                let dark = loaded.theme.resolves_dark(system_dark);
                let r = resolve_from_tokens(dark, &loaded.theme.tokens_for(dark));
                CustomThemeView {
                    slug: loaded.slug.as_str().into(),
                    name: loaded.theme.name.as_str().into(),
                    dark,
                    bg: r.bg.to_slint(),
                    surface: r.surface.to_slint(),
                    accent: r.accent.to_slint(),
                    now: r.now.to_slint(),
                }
            })
            .collect();

        self.with_ui(|ui| {
            let t = ui.global::<Theme>();
            t.set_choice(match mode {
                ThemeMode::System => ThemeChoice::System,
                ThemeMode::Light => ThemeChoice::Light,
                ThemeMode::Dark => ThemeChoice::Dark,
            });
            t.set_style(style_to_choice(style));
            t.set_dark(resolved.dark);
            t.set_mica(resolved.mica);
            t.set_retro(resolved.retro);
            t.set_high_contrast(resolved.high_contrast);
            t.set_oled(resolved.oled);
            t.set_font_family(system::font_family_for(lang, resolved.retro).into());
            t.set_mono(system::mono_font(resolved.retro).into());

            t.set_bg(resolved.bg.to_slint());
            t.set_window_bg(resolved.window_bg.to_slint());
            t.set_sidebar(resolved.sidebar.to_slint());
            t.set_divider(resolved.divider.to_slint());
            t.set_surface(resolved.surface.to_slint());
            t.set_card_edge(resolved.card_edge.to_slint());
            t.set_surface_2(resolved.surface_2.to_slint());
            t.set_track(resolved.track.to_slint());
            t.set_thumb(resolved.thumb.to_slint());
            t.set_field(resolved.field.to_slint());

            t.set_text(resolved.text.to_slint());
            t.set_text_2(resolved.text_2.to_slint());
            t.set_muted(resolved.muted.to_slint());
            t.set_faint(resolved.faint.to_slint());

            t.set_line(resolved.line.to_slint());
            t.set_line_strong(resolved.line_strong.to_slint());
            t.set_col_line(resolved.col_line.to_slint());
            t.set_today_col(resolved.today_col.to_slint());
            t.set_progress_track(resolved.progress_track.to_slint());

            t.set_accent(resolved.accent.to_slint());
            t.set_on_accent(resolved.on_accent.to_slint());
            t.set_accent_fill(resolved.accent_fill.to_slint());
            t.set_hover(resolved.hover.to_slint());
            t.set_pressed(resolved.pressed.to_slint());

            t.set_now(resolved.now.to_slint());
            t.set_now_text(resolved.now_text.to_slint());
            t.set_on_now(resolved.on_now.to_slint());
            t.set_danger(resolved.danger.to_slint());
            t.set_warn_fill(resolved.warn_fill.to_slint());
            t.set_warn_ink(resolved.warn_ink.to_slint());
            t.set_scrim(resolved.scrim.to_slint());
            t.set_shadow(resolved.shadow.to_slint());

            t.set_toast_bg(resolved.toast_bg.to_slint());
            t.set_toast_fg(resolved.toast_fg.to_slint());
            t.set_toast_action(resolved.toast_action.to_slint());
            t.set_toast_action_fg(resolved.toast_action_fg.to_slint());

            t.set_course_fill(view::model(resolved.courses.fill.iter().map(|c| c.to_slint()).collect()));
            t.set_course_ink(view::model(resolved.courses.ink.iter().map(|c| c.to_slint()).collect()));
            t.set_course_dot(view::model(resolved.courses.dot.iter().map(|c| c.to_slint()).collect()));

            t.set_radius(resolved.radius);
            t.set_radius_small(resolved.radius_small);
            t.set_radius_block(resolved.radius_block);
            t.set_border_width(resolved.border_width);
            t.set_block_border(resolved.block_border);

            let ts = ui.global::<ThemeState>();
            ts.set_custom_themes(view::model(custom_views));
            ts.set_active_custom(active_custom.into());
            ts.set_use_windows_accent(use_win_accent);
            ts.set_windows_accent_available(win_accent.is_some());
            ts.set_mica_transparency(i32::from(mica_transparency));
            ts.set_windows_transparency_enabled(win_transparency);
            ts.set_retro_unlocked(retro_unlocked);
            ts.set_system_high_contrast(system_hc);

            system::apply_window_chrome(ui.window(), resolved.window_chrome());
        });
    }

    /// Syncs maximize/restore icon and Windows 11 Snap Layout hover state for the custom title bar.
    pub fn sync_window_state(&self) {
        self.ensure_window_chrome();
        self.with_ui(|ui| {
            let ws = ui.global::<WindowState>();
            let max = system::is_maximized(ui.window());
            if ws.get_maximized() != max {
                ws.set_maximized(max);
            }
            let hovered = dili_platform::maximize_button_hovered();
            if ws.get_max_hovered() != hovered {
                ws.set_max_hovered(hovered);
            }
        });
    }

    /// For `--theme <name>` CLI screenshot verification (without writing to user settings).
    pub fn set_cli_theme(&self, name: &str) -> Result<(), String> {
        let (style, mode) = match name {
            "default" | "default-light" => (ThemeStyle::Default, Some(ThemeMode::Light)),
            "default-dark" => (ThemeStyle::Default, Some(ThemeMode::Dark)),
            "mica" | "mica-light" => (ThemeStyle::Mica, Some(ThemeMode::Light)),
            "mica-dark" => (ThemeStyle::Mica, Some(ThemeMode::Dark)),
            "oled" => (ThemeStyle::Oled, Some(ThemeMode::Dark)),
            "high-contrast" | "hc-light" => (ThemeStyle::HighContrast, Some(ThemeMode::Light)),
            "hc-dark" => (ThemeStyle::HighContrast, Some(ThemeMode::Dark)),
            "retro" | "retro-light" => (ThemeStyle::Retro, Some(ThemeMode::Light)),
            "retro-dark" => (ThemeStyle::Retro, Some(ThemeMode::Dark)),
            other => {
                return Err(format!(
                    "unknown --theme {other} (expected default-light, default-dark, mica-light, mica-dark, oled, hc-light, hc-dark, retro-light, retro-dark)"
                ));
            }
        };
        {
            let mut st = self.state.borrow_mut();
            st.settings.theme_style = style;
            if let Some(m) = mode {
                st.settings.theme = m;
            }
            if style == ThemeStyle::Retro {
                st.settings.retro_unlocked = true;
            }
        }
        self.apply_active_theme();
        Ok(())
    }
}
