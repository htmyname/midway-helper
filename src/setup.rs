//! The screen shown until Dota reports the player's hero. It says what is missing to
//! connect, and offers to browse the shop meanwhile.

use std::io;

use eframe::egui::{self, Align, Color32, Frame, Layout, RichText, TextureHandle, Ui, Vec2};

use crate::{
    dota_status::{GSI_OPTION, Status},
    settings::Lang,
    style,
    updates::Version,
};

pub enum Action {
    Install,
    Retry,
    SwitchPort,
    /// Open the shop without a hero, to look up recipes.
    Browse,
    /// Open the download page of a newer version.
    Download(Version),
}

/// What the connection screen needs to know about Dota and the local GSI listener.
pub struct Connection<'a> {
    pub listener_error: Option<&'a io::Error>,
    pub port: u16,
    pub configuration: &'a io::Result<bool>,
    pub connected: bool,
    /// Dota is in a turbo, normal, ranked or custom match, where the helper does nothing.
    pub outside_event: bool,
    pub dota: Status,
    /// Dota runs in exclusive fullscreen while the overlay is on, so it cannot show.
    pub fullscreen: bool,
    /// A newer version on GitHub.
    pub update: Option<Version>,
    /// Whether the app checks GitHub for new versions, to say so.
    pub checks_updates: bool,
}

pub fn show(ui: &mut Ui, lang: Lang, icon: Option<&TextureHandle>, connection: &Connection) -> Option<Action> {
    let bounds = ui.max_rect();
    style::gradient(ui.painter(), bounds, style::TIP_BODY, style::SHOP_BG);
    let t = |es, en| if lang == Lang::Es { es } else { en };
    let title = title(lang, connection);

    egui::ScrollArea::vertical().id_salt("dota-setup").auto_shrink(false).show(ui, |ui| {
        ui.add_space(((bounds.height() - 460.0) / 2.0).clamp(36.0, 72.0));
        let width = (ui.available_width() - 32.0).clamp(0.0, 454.0);
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                if let Some(icon) = icon {
                    ui.add(egui::Image::new((icon.id(), Vec2::splat(64.0))));
                    ui.add_space(12.0);
                }
                ui.label(RichText::new(title).font(style::bold(26.0)).color(style::TEXT));
                ui.add_space(10.0);
                if connection.fullscreen {
                    ui.label(RichText::new(fullscreen_warning(lang)).font(style::regular(15.0)).color(style::GOLD));
                    ui.add_space(8.0);
                }
                let action = steps(ui, lang, connection);
                ui.add_space(18.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(RichText::new(t("Mientras tanto puedes ver todas las recetas.",
                    "Meanwhile you can look up every recipe."))
                    .font(style::regular(15.0)).color(style::TEXT_DIM));
                ui.add_space(4.0);
                if button(ui, t("Ver tienda", "Browse the shop"), false) {
                    return Some(Action::Browse);
                }
                if let Some(version) = connection.update {
                    ui.add_space(14.0);
                    let text = match lang {
                        Lang::Es => format!("Hay una versión nueva: {version}"),
                        Lang::En => format!("A new version is out: {version}"),
                    };
                    ui.label(RichText::new(text).font(style::semibold(15.0)).color(style::GOLD));
                    if button(ui, t("Descargar", "Download"), true) {
                        return Some(Action::Download(version));
                    }
                }
                if connection.checks_updates {
                    ui.add_space(14.0);
                    ui.label(RichText::new(t(
                        "Midway Helper consulta GitHub para avisarte de versiones nuevas. Puedes desactivarlo en el engranaje.",
                        "Midway Helper checks GitHub for new versions. You can turn this off in the gear menu.",
                    )).font(style::regular(13.0)).color(style::HINT));
                }
                action
            }).inner
        }).inner
    }).inner
}

/// The screen's headline: what is missing, most urgent first.
pub fn title(lang: Lang, connection: &Connection) -> &'static str {
    let t = |es, en| if lang == Lang::Es { es } else { en };
    if connection.listener_error.is_some() {
        t("La conexión con Dota está bloqueada", "The connection to Dota is blocked")
    } else if connection.connected && connection.outside_event {
        t("Esta partida no es del evento", "This match is not the event")
    } else if connection.connected {
        t("Elige tu héroe en Dota", "Choose your hero in Dota")
    } else if matches!(connection.configuration, Ok(true)) {
        match connection.dota {
            Status::Closed => t("Dota no está abierto", "Dota is not running"),
            Status::WithoutGsi => t("Reinicia Dota con GSI", "Restart Dota with GSI"),
            _ => t("Esperando los datos de Dota", "Waiting for Dota's game data"),
        }
    } else {
        t("Conecta Midway Helper con Dota", "Connect Midway Helper to Dota")
    }
}

/// Said where the overlay would otherwise silently not show.
pub fn fullscreen_warning(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Dota está en pantalla completa: el overlay no puede mostrarse encima. Cámbialo a Ventana sin bordes en Opciones › Video.",
        Lang::En => "Dota is in fullscreen mode: the overlay cannot show over it. Switch to Borderless Window in Options › Video.",
    }
}

fn steps(ui: &mut Ui, lang: Lang, connection: &Connection) -> Option<Action> {
    let t = |es, en| if lang == Lang::Es { es } else { en };
    let configured = matches!(connection.configuration, Ok(true));
    let dota = connection.dota;
    if let Some(error) = connection.listener_error {
        let detail = if error.kind() == io::ErrorKind::AddrInUse {
            t("El puerto local está en uso. Cambia al puerto alternativo y reinicia Dota para volver a conectar.",
                "The local port is in use. Switch to the alternate port and restart Dota to reconnect.")
        } else {
            t("Windows no pudo abrir la conexión local. Reintenta para que Dota pueda enviar tu héroe.",
                "Windows could not open the local connection. Retry so Dota can send your hero.")
        };
        ui.label(RichText::new(detail).font(style::regular(16.0)).color(style::HEADER))
            .on_hover_text(format!("{error} • 127.0.0.1:{}", connection.port));
        ui.add_space(12.0);
        let action = ui.horizontal_wrapped(|ui| {
            if button(ui, t("Usar otro puerto", "Use another port"), true) {
                return Some(Action::SwitchPort);
            }
            button(ui, t("Reintentar conexión", "Retry connection"), false).then_some(Action::Retry)
        }).inner;
        if let Err(error) = connection.configuration {
            ui.label(RichText::new(t("No se pudo cambiar el puerto. Revisa que la carpeta de Dota permita guardar la configuración.",
                "Could not change ports. Check that the Dota folder allows saving the configuration."))
                .font(style::regular(14.0)).color(style::GOLD)).on_hover_text(error.to_string());
        }
        return action;
    }
    if connection.connected && connection.outside_event {
        ui.label(RichText::new(t("Midway Helper solo funciona en partidas de la Calle de la Locura (Midway of Madness). En turbo, normal, ranked o mapas custom no detecta tu héroe ni se abre con la tecla de la tienda.",
            "Midway Helper only works in Midway of Madness matches. In turbo, normal, ranked or custom games it does not detect your hero or open with the shop key."))
            .font(style::regular(16.0)).color(style::HEADER));
        return None;
    }
    if connection.connected {
        ui.label(RichText::new(t("Dota ya está conectado. Entra a una partida y selecciona tu héroe para abrir la tienda.",
            "Dota is connected. Join a match and select your hero to open the shop."))
            .font(style::regular(16.0)).color(style::HEADER));
        return None;
    }
    if dota == Status::WithoutGsi {
        ui.label(RichText::new(t("Dota está abierto sin -gamestateintegration.",
            "Dota is running without -gamestateintegration.")).font(style::regular(16.0)).color(style::HEADER));
    } else if dota == Status::RunningUnknown {
        ui.label(RichText::new(t("Dota está abierto. Windows no mostró sus opciones de inicio.",
            "Dota is running. Windows did not provide its launch options."))
            .font(style::regular(16.0)).color(style::HEADER));
    } else if dota == Status::WithGsi && configured {
        ui.label(RichText::new(t("Dota está abierto con GSI. Elige un héroe en una partida. Si acabas de cambiar la configuración, reinicia Dota.",
            "Dota is running with GSI. Choose a hero in a match. If you just changed the configuration, restart Dota."))
            .font(style::regular(16.0)).color(style::HEADER));
        return None;
    }

    let mut action = None;
    if !configured {
        step(ui, "1", t("Instala la integración", "Install the integration"), |ui| {
            if button(ui, t("Instalar configuración de GSI", "Install GSI configuration"), true) {
                action = Some(Action::Install);
            }
            if let Err(error) = connection.configuration {
                let detail = match error.kind() {
                    io::ErrorKind::NotFound => t("No encontramos Dota 2. Instálalo en Steam y vuelve a intentar.",
                        "Dota 2 was not found. Install it in Steam and try again."),
                    io::ErrorKind::AlreadyExists => t("Ya hay otro archivo GSI de Midway Helper. Revisa o mueve ese archivo y vuelve a intentar.",
                        "There is already a different Midway Helper GSI file. Check or move that file and try again."),
                    _ => t("Windows impidió guardar el archivo. Revisa los permisos de la carpeta de Dota y vuelve a intentar.",
                        "Windows could not save the file. Check access to the Dota folder and try again."),
                };
                ui.label(RichText::new(detail).font(style::regular(14.0)).color(style::GOLD))
                    .on_hover_text(error.to_string());
            }
        });
    }
    step(ui, if configured { "1" } else { "2" }, t("Añade la opción de inicio en Steam", "Add the Steam launch option"), |ui| {
        ui.label(t("Dota 2 › Propiedades › General › Opciones de lanzamiento",
            "Dota 2 › Properties › General › Launch Options"));
        Frame::new().fill(style::SEARCH_BG).corner_radius(4).inner_margin(8).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.monospace(GSI_OPTION);
                let id = ui.scope_id().with("copied-launch-option");
                let copied = ui.data(|data| data.get_temp::<bool>(id).unwrap_or(false));
                if button(ui, if copied { t("Copiado", "Copied") } else { t("Copiar", "Copy") }, false) {
                    ui.ctx().copy_text(GSI_OPTION.to_owned());
                    ui.data_mut(|data| data.insert_temp(id, true));
                }
            });
        });
    });
    let finish = if dota == Status::Closed {
        t("Abre Dota y elige tu héroe", "Open Dota and choose your hero")
    } else {
        t("Reinicia Dota y elige tu héroe", "Restart Dota and choose your hero")
    };
    step(ui, if configured { "2" } else { "3" }, finish, |_| {});
    action
}

fn step(ui: &mut Ui, number: &str, label: &str, contents: impl FnOnce(&mut Ui)) {
    ui.add_space(7.0);
    ui.horizontal_top(|ui| {
        ui.label(
            RichText::new(number)
                .font(style::semibold(16.0))
                .color(style::GOLD),
        );
        ui.add_space(5.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(label).font(style::semibold(17.0)));
            contents(ui);
        });
    });
}

fn button(ui: &mut Ui, text: &str, primary: bool) -> bool {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(10.0, 5.0);
        let tint = if primary {
            Color32::from_rgb(33, 25, 16)
        } else {
            style::TEXT
        };
        let button = egui::Button::new(RichText::new(text).font(style::semibold(15.0)).color(tint))
            .min_size(Vec2::new(0.0, 34.0));
        ui.add(if primary {
            button.fill(style::GOLD)
        } else {
            button
        })
        .clicked()
    })
    .inner
}
