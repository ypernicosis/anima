//! Adaptador opcional entre os tokens do `techne_ui` e o egui 0.38.
//!
//! Habilitado pela feature `egui-adapter`. O núcleo do crate continua sem
//! depender de egui; este módulo apenas traduz [`Theme`] e [`Preferences`] para
//! a API do egui:
//!
//! * [`to_color32`] e [`to_stroke`] convertem cores [`Rgba`] para `Color32` e
//!   `Stroke`;
//! * [`visuals_from_theme`] monta um [`egui::Visuals`] completo (claro, escuro
//!   ou alto contraste) a partir dos tokens;
//! * [`apply_style_tokens`] aplica espaçamento (escala de 4 px), tipografia e
//!   `animation_time` a um `egui::Style`;
//! * [`apply_theme`] publica o tema no [`egui::Context`] (tema, `Visuals`,
//!   estilo global e zoom);
//! * [`apply_zoom`] / [`effective_pixels_per_point`] aplicam o zoom com clamp
//!   em `0.8..=2.0` sobre o `pixels_per_point` nativo da plataforma.
//!
//! # Notas sobre o egui 0.38
//!
//! * O egui 0.38 não expõe um campo `reduce_motion` em `Options`/`Style` (o
//!   campo existente é `Style::animation_time`). Por isso `reduced_motion` é
//!   mantido em [`Preferences`] e, no adaptador, zera `animation_time` quando
//!   ativo. A preferência continua disponível para widgets e para o backend
//!   nativo.
//! * `Context::set_pixels_per_point` converte o valor em `zoom_factor`
//!   (`pixels_per_point / native_pixels_per_point`). Para que o zoom seja
//!   exatamente `prefs.zoom`, calculamos `base * zoom`, onde `base` é
//!   `ctx.native_pixels_per_point()` (ou `1.0` quando desconhecido).
//! * `Context::run` não existe nesta versão; o zoom definido por
//!   `set_pixels_per_point` passa a valer no início do próximo pass
//!   (`begin_pass`/`run_ui`).
//! * O alto contraste usa o tema escuro do egui como base (`dark_mode = true`)
//!   e sobrescreve as cores com a paleta de alto contraste.

use crate::theme::{clamp_zoom, Preferences, Rgba, Theme, ThemeMode, MAX_ZOOM, MIN_ZOOM};
use egui::style::{CodeVisuals, Selection, WidgetVisuals};
use egui::{
    vec2, Color32, Context, CornerRadius, FontId, GridStyle, Margin, Stroke, TextStyle,
    Theme as EguiTheme, ThemePreference, Visuals,
};

/// Converte um [`Rgba`] (alfa não pré-multiplicado) em `egui::Color32`.
///
/// `Color32` armazena os canais já pré-multiplicados em 8 bits, então cores
/// translúcidas podem sofrer arredondamento de ±1 ao serem lidas de volta.
pub fn to_color32(color: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

/// Converte um [`Rgba`] e uma espessura em `egui::Stroke`.
pub fn to_stroke(color: Rgba, width: f32) -> Stroke {
    Stroke::new(width, to_color32(color))
}

fn radius_u8(px: f32) -> u8 {
    if px.is_finite() {
        px.round().clamp(0.0, 255.0) as u8
    } else {
        0
    }
}

fn margin_i8(px: f32) -> i8 {
    if px.is_finite() {
        px.round().clamp(0.0, 127.0) as i8
    } else {
        0
    }
}

/// Ordem canônica dos estilos do egui afetados por [`apply_style_tokens`].
pub fn apply_style_tokens(style: &mut egui::Style, theme: &Theme, prefs: &Preferences) {
    let spacing = &theme.spacing;

    style.spacing.item_spacing = vec2(spacing.sm, spacing.xs);
    style.spacing.button_padding = vec2(spacing.md, spacing.xs);
    style.spacing.window_margin = Margin::same(margin_i8(spacing.md));
    style.spacing.menu_margin = Margin::same(margin_i8(spacing.sm));
    style.spacing.interact_size = vec2(spacing.steps(10), theme.fonts.body + spacing.sm);
    style.spacing.indent = spacing.lg;
    style.spacing.icon_width = spacing.lg;
    style.spacing.icon_width_inner = spacing.md;
    style.spacing.icon_spacing = spacing.sm;
    style.spacing.combo_width = spacing.steps(20);
    style.spacing.text_edit_width = spacing.steps(40);

    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(theme.fonts.small));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(theme.fonts.body));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(theme.fonts.body));
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::proportional(theme.fonts.heading),
    );
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(theme.fonts.mono));

    // egui 0.38 não possui `Options::reduce_motion`; `animation_time = 0.0`
    // desliga as animações de widgets/scroll. O padrão do egui é 0.2 s.
    style.animation_time = if prefs.reduced_motion { 0.0 } else { 0.2 };
}

/// Converte um [`Theme`] em `egui::Visuals`.
///
/// O tema claro parte de `Visuals::light()`, o escuro e o alto contraste de
/// `Visuals::dark()`, e todos os tokens de cor relevantes são sobrescritos:
/// fundos de painel/janela, texto, texto fraco, seleção, foco (estado `active`
/// dos widgets), botões, avisos/erros, código e grade.
pub fn visuals_from_theme(theme: &Theme) -> Visuals {
    let mut visuals = match theme.mode {
        ThemeMode::Light => Visuals::light(),
        ThemeMode::Dark | ThemeMode::HighContrast => Visuals::dark(),
    };
    visuals.dark_mode = theme.mode.is_dark();

    let panel = to_color32(theme.panel);
    let surface = to_color32(theme.surface);
    let surface_hover = to_color32(theme.surface_hover);
    let text = to_color32(theme.text);
    let text_muted = to_color32(theme.text_muted);
    let accent = to_color32(theme.accent);
    let accent_text = to_color32(theme.accent_text);
    let border = to_color32(theme.border);
    let border_focus = to_color32(theme.border_focus);
    let radius_sm = CornerRadius::same(radius_u8(theme.radii.sm));
    let radius_md = CornerRadius::same(radius_u8(theme.radii.md));
    let radius_lg = CornerRadius::same(radius_u8(theme.radii.lg));

    visuals.override_text_color = Some(text);
    visuals.weak_text_color = Some(text_muted);
    visuals.weak_text_alpha = 1.0;
    visuals.hyperlink_color = accent;
    visuals.faint_bg_color = surface;
    visuals.extreme_bg_color = to_color32(theme.background);
    visuals.text_edit_bg_color = Some(surface);
    visuals.code = CodeVisuals {
        bg_color: surface,
        stroke: to_stroke(theme.border, 1.0),
        text_color: Some(text),
        corner_radius: radius_sm,
        margin: Margin::same(margin_i8(theme.spacing.xs)),
    };
    visuals.warn_fg_color = to_color32(theme.warning);
    visuals.error_fg_color = to_color32(theme.danger);

    visuals.window_fill = panel;
    visuals.window_stroke = Stroke::new(1.0, border);
    visuals.window_corner_radius = radius_lg;
    visuals.menu_corner_radius = radius_md;
    visuals.panel_fill = panel;

    visuals.selection = Selection {
        bg_fill: to_color32(theme.selection),
        stroke: Stroke::new(1.0, to_color32(theme.selection_text)),
    };

    visuals.grid = GridStyle {
        striped: true,
        stripe_fill: Some(surface),
    };

    visuals.widgets.noninteractive = WidgetVisuals {
        bg_fill: panel,
        weak_bg_fill: panel,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: radius_sm,
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    };
    visuals.widgets.inactive = WidgetVisuals {
        bg_fill: surface,
        weak_bg_fill: surface,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: radius_md,
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    };
    visuals.widgets.hovered = WidgetVisuals {
        bg_fill: surface_hover,
        weak_bg_fill: surface_hover,
        bg_stroke: Stroke::new(1.0, border_focus),
        corner_radius: radius_md,
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    };
    // Estado pressionado/focado: preenchimento de acento com texto de acento e
    // anel de foco visível de 2 px.
    visuals.widgets.active = WidgetVisuals {
        bg_fill: accent,
        weak_bg_fill: accent,
        bg_stroke: Stroke::new(2.0, border_focus),
        corner_radius: radius_md,
        fg_stroke: Stroke::new(1.0, accent_text),
        expansion: 0.0,
    };
    visuals.widgets.open = WidgetVisuals {
        bg_fill: surface,
        weak_bg_fill: surface_hover,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: radius_md,
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    };

    visuals
}

/// Calcula `pixels_per_point` efetivo a partir da base nativa e do zoom.
///
/// O zoom é limitado a [`MIN_ZOOM`]..=[`MAX_ZOOM`]; base inválida (não finita
/// ou <= 0) é tratada como `1.0`.
pub fn effective_pixels_per_point(base: f32, zoom: f32) -> f32 {
    let base = if base.is_finite() && base > 0.0 {
        base
    } else {
        1.0
    };
    base * clamp_zoom(zoom)
}

/// Aplica o zoom ao contexto egui, respeitando o `pixels_per_point` nativo.
///
/// O valor efetivo é `base * clamp(zoom, MIN_ZOOM, MAX_ZOOM)`, onde `base` é
/// `ctx.native_pixels_per_point()` (ou `1.0` se indisponível). O egui aplica o
/// novo `zoom_factor` no início do próximo pass.
pub fn apply_zoom(ctx: &Context, zoom: f32) {
    let base = ctx
        .native_pixels_per_point()
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(1.0);
    let clamped_zoom = clamp_zoom(zoom);
    ctx.set_pixels_per_point(effective_pixels_per_point(base, clamped_zoom));
}

/// Publica tema, preferências e zoom no [`egui::Context`].
///
/// Efeitos:
///
/// 1. define `ThemePreference` do egui (`Light` para o tema claro, `Dark` para
///    escuro e alto contraste);
/// 2. aplica [`visuals_from_theme`] ao estilo ativo via `ctx.set_visuals`;
/// 3. aplica espaçamento, tipografia e `animation_time` (zerado quando
///    `reduced_motion`) aos estilos claro e escuro via `ctx.all_styles_mut`;
/// 4. aplica o zoom via [`apply_zoom`] (clamp `0.8..=2.0`).
///
/// Deve ser chamada sempre que o tema ou as preferências mudarem; chamar de
/// novo com os mesmos valores é idempotente.
pub fn apply_theme(ctx: &Context, theme: &Theme, prefs: &Preferences) {
    let preference = match theme.mode {
        ThemeMode::Light => ThemePreference::Light,
        ThemeMode::Dark | ThemeMode::HighContrast => ThemePreference::Dark,
    };
    ctx.set_theme(preference);
    let visuals = visuals_from_theme(theme);
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| apply_style_tokens(style, theme, prefs));
    apply_zoom(ctx, prefs.zoom);
}

/// Tema do egui correspondente ao modo (útil para `style_of`/`set_visuals_of`).
pub fn egui_theme_for_mode(mode: ThemeMode) -> EguiTheme {
    match mode {
        ThemeMode::Light => EguiTheme::Light,
        ThemeMode::Dark | ThemeMode::HighContrast => EguiTheme::Dark,
    }
}

/// Limite de zoom exposto para conveniência de consumidores do adaptador.
pub const ZOOM_RANGE: (f32, f32) = (MIN_ZOOM, MAX_ZOOM);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::ActionId;
    use crate::theme::ThemeMode;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "esperado {b}, obtido {a}");
    }

    #[test]
    fn color_and_stroke_conversion() {
        let color = Rgba::new(15, 23, 42, 115);
        let converted = to_color32(color);
        // Color32 armazena canais pré-multiplicados; a conversão é a mesma de
        // `from_rgba_unmultiplied` e preserva o alfa.
        assert_eq!(converted, Color32::from_rgba_unmultiplied(15, 23, 42, 115));
        assert_eq!(converted.a(), 115);
        let opaque = to_color32(Rgba::from_hex("#1D4ED8").expect("hex"));
        assert_eq!(opaque, Color32::from_rgb(29, 78, 216));
        assert_eq!(opaque.to_srgba_unmultiplied(), [29, 78, 216, 255]);
        let stroke = to_stroke(Rgba::BLACK, 2.0);
        assert_eq!(stroke.width, 2.0);
        assert_eq!(stroke.color, Color32::BLACK);
    }

    #[test]
    fn visuals_differ_between_light_dark_and_high_contrast() {
        let light_theme = Theme::for_mode(ThemeMode::Light);
        let dark_theme = Theme::for_mode(ThemeMode::Dark);
        let hc_theme = Theme::for_mode(ThemeMode::HighContrast);

        let light = visuals_from_theme(&light_theme);
        let dark = visuals_from_theme(&dark_theme);
        let hc = visuals_from_theme(&hc_theme);
        assert_ne!(light, dark);
        assert_ne!(dark, hc);
        assert_ne!(light, hc);
        assert!(!light.dark_mode);
        assert!(dark.dark_mode);
        assert!(hc.dark_mode);

        for (theme, visuals) in [
            (&light_theme, &light),
            (&dark_theme, &dark),
            (&hc_theme, &hc),
        ] {
            assert_eq!(visuals.panel_fill, to_color32(theme.panel));
            assert_eq!(visuals.window_fill, to_color32(theme.panel));
            assert_eq!(visuals.override_text_color, Some(to_color32(theme.text)));
            assert_eq!(visuals.weak_text_color, Some(to_color32(theme.text_muted)));
            assert_eq!(visuals.hyperlink_color, to_color32(theme.accent));
            assert_eq!(visuals.warn_fg_color, to_color32(theme.warning));
            assert_eq!(visuals.error_fg_color, to_color32(theme.danger));
            assert_eq!(visuals.selection.bg_fill, to_color32(theme.selection));
            assert_eq!(
                visuals.selection.stroke.color,
                to_color32(theme.selection_text)
            );
            assert_eq!(visuals.widgets.inactive.bg_fill, to_color32(theme.surface));
            assert_eq!(
                visuals.widgets.hovered.bg_fill,
                to_color32(theme.surface_hover)
            );
            assert_eq!(visuals.widgets.active.bg_fill, to_color32(theme.accent));
            assert_eq!(
                visuals.widgets.active.fg_stroke.color,
                to_color32(theme.accent_text)
            );
            assert_eq!(visuals.widgets.active.bg_stroke.width, 2.0);
            assert_eq!(visuals.code.bg_color, to_color32(theme.surface));
        }
        // Alto contraste: fundo preto puro e texto branco.
        assert_eq!(hc.panel_fill, Color32::from_rgb(10, 10, 10));
        assert_eq!(hc.override_text_color, Some(Color32::WHITE));
        assert_eq!(hc.widgets.active.bg_fill, Color32::from_rgb(255, 255, 0));
        assert_eq!(hc.widgets.active.fg_stroke.color, Color32::BLACK);
        // Claro e escuro têm fundos distintos.
        assert_ne!(light.panel_fill, dark.panel_fill);
    }

    fn make_context() -> Context {
        Context::default()
    }

    fn begin_and_end_pass(ctx: &Context) {
        ctx.begin_pass(egui::RawInput::default());
        let mut output = ctx.end_pass();
        // O epaint 0.38 exige que `TexturesDelta` seja tratado ou limpo antes
        // de ser descartado; em teste não há backend de textura.
        output.textures_delta.clear();
    }

    #[test]
    fn apply_theme_updates_context_visuals_styles_and_tokens() {
        let ctx = make_context();
        let prefs = Preferences::new(ThemeMode::Light, false, 1.0);
        let theme = Theme::for_mode(ThemeMode::Light);
        apply_theme(&ctx, &theme, &prefs);
        let style = ctx.global_style();
        assert!(!style.visuals.dark_mode);
        assert_eq!(style.visuals.panel_fill, to_color32(theme.panel));
        assert_eq!(
            style.visuals.override_text_color,
            Some(to_color32(theme.text))
        );
        approx(
            style.text_styles.get(&TextStyle::Body).expect("body").size,
            theme.fonts.body,
        );
        approx(
            style
                .text_styles
                .get(&TextStyle::Monospace)
                .expect("mono")
                .size,
            theme.fonts.mono,
        );
        assert_eq!(
            style.spacing.item_spacing,
            vec2(theme.spacing.sm, theme.spacing.xs)
        );
        assert_eq!(
            style.spacing.button_padding,
            vec2(theme.spacing.md, theme.spacing.xs)
        );
        approx(style.animation_time, 0.2);

        let light_visuals = style.visuals.clone();

        // Troca para escuro.
        let dark_prefs = Preferences::new(ThemeMode::Dark, false, 1.0);
        let dark_theme = Theme::for_mode(ThemeMode::Dark);
        apply_theme(&ctx, &dark_theme, &dark_prefs);
        let dark_style = ctx.global_style();
        assert!(dark_style.visuals.dark_mode);
        assert_eq!(dark_style.visuals.panel_fill, to_color32(dark_theme.panel));
        assert_ne!(dark_style.visuals, light_visuals);
        assert_eq!(ctx.theme(), EguiTheme::Dark);

        // Alto contraste.
        let hc_prefs = Preferences::new(ThemeMode::HighContrast, false, 1.0);
        let hc_theme = Theme::for_mode(ThemeMode::HighContrast);
        apply_theme(&ctx, &hc_theme, &hc_prefs);
        let hc_style = ctx.global_style();
        assert!(hc_style.visuals.dark_mode);
        assert_ne!(hc_style.visuals, dark_style.visuals);
        assert_eq!(hc_style.visuals.panel_fill, to_color32(hc_theme.panel));
        assert_eq!(
            hc_style.visuals.widgets.active.bg_fill,
            to_color32(hc_theme.accent)
        );

        // Volta para claro: preferência e visuals acompanham.
        apply_theme(&ctx, &theme, &prefs);
        assert_eq!(ctx.theme(), EguiTheme::Light);
        assert_eq!(ctx.global_style().visuals, light_visuals);
        assert_eq!(egui_theme_for_mode(ThemeMode::Light), EguiTheme::Light);
        assert_eq!(
            egui_theme_for_mode(ThemeMode::HighContrast),
            EguiTheme::Dark
        );
    }

    #[test]
    fn apply_theme_all_styles_and_reduced_motion() {
        let ctx = make_context();
        let theme = Theme::for_mode(ThemeMode::Dark);
        let prefs = Preferences::new(ThemeMode::Dark, true, 1.0);
        apply_theme(&ctx, &theme, &prefs);
        let style = ctx.global_style();
        approx(style.animation_time, 0.0);
        // Ambos os estilos (claro/escuro) recebem espaçamento e tipografia.
        for egui_theme in [EguiTheme::Light, EguiTheme::Dark] {
            let style = ctx.style_of(egui_theme);
            assert_eq!(
                style.spacing.item_spacing,
                vec2(theme.spacing.sm, theme.spacing.xs)
            );
            approx(
                style
                    .text_styles
                    .get(&TextStyle::Heading)
                    .expect("heading")
                    .size,
                theme.fonts.heading,
            );
            approx(style.animation_time, 0.0);
        }
        // Reduced motion desligado restaura a duração padrão (0.2 s).
        let prefs = Preferences::new(ThemeMode::Dark, false, 1.0);
        apply_theme(&ctx, &theme, &prefs);
        approx(ctx.global_style().animation_time, 0.2);
    }

    #[test]
    fn apply_zoom_and_pixels_per_point_are_clamped() {
        // Função pura.
        approx(effective_pixels_per_point(1.0, 1.0), 1.0);
        approx(effective_pixels_per_point(2.0, 1.5), 3.0);
        approx(effective_pixels_per_point(1.0, 0.1), MIN_ZOOM);
        approx(effective_pixels_per_point(2.0, 9.0), 2.0 * MAX_ZOOM);
        approx(effective_pixels_per_point(f32::NAN, 1.5), 1.5);
        approx(effective_pixels_per_point(-3.0, 1.5), 1.5);
        approx(effective_pixels_per_point(1.0, f32::INFINITY), 1.0);
        approx(effective_pixels_per_point(1.0, 0.8), 0.8);
        approx(effective_pixels_per_point(1.0, 2.0), 2.0);
        assert_eq!(ZOOM_RANGE, (MIN_ZOOM, MAX_ZOOM));

        // Contexto: zoom acima do máximo é limitado a 2.0.
        let ctx = make_context();
        let theme = Theme::for_mode(ThemeMode::Dark);
        let prefs = Preferences {
            theme_mode: ThemeMode::Dark,
            reduced_motion: false,
            zoom: 5.0,
        };
        apply_theme(&ctx, &theme, &prefs);
        begin_and_end_pass(&ctx);
        approx(ctx.zoom_factor(), MAX_ZOOM);
        approx(ctx.pixels_per_point(), MAX_ZOOM);

        // Zoom abaixo do mínimo é limitado a 0.8.
        let ctx = make_context();
        let prefs = Preferences {
            theme_mode: ThemeMode::Light,
            reduced_motion: false,
            zoom: 0.1,
        };
        apply_theme(&ctx, &theme, &prefs);
        begin_and_end_pass(&ctx);
        approx(ctx.zoom_factor(), MIN_ZOOM);

        // Zoom dentro do intervalo é aplicado como está.
        let ctx = make_context();
        let prefs = Preferences::new(ThemeMode::Dark, false, 1.25);
        apply_theme(&ctx, &theme, &prefs);
        begin_and_end_pass(&ctx);
        approx(ctx.zoom_factor(), 1.25);

        // apply_zoom diretamente com valor não finito cai para 1.0.
        let ctx = make_context();
        apply_zoom(&ctx, f32::NAN);
        begin_and_end_pass(&ctx);
        approx(ctx.zoom_factor(), 1.0);
    }

    #[test]
    fn command_types_remain_usable_without_ui_types() {
        // Sanidade de que o adaptador não altera o modelo de comandos.
        let id = ActionId::new("view:palette");
        assert_eq!(id.as_str(), "view:palette");
    }
}
