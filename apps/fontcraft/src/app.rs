//! The app: the services it installs (the Host, settings, the suite's appearance) and the window's shell over its views.

use std::sync::Arc;
use std::time::Instant;

use craft::dialogs::service::{FilePanels, FileService};
use craft::egui::{Context, Ui};
use craft::host::{ThreadJobs, Wake};
use craft::i18n::Direction;
use craft::keymap::KeymapCommands;
use craft::prelude::{AppInfo, Host};
use craft::settings::{SaveStatus, SharedSettings};
use craft::ui::contract::CommandSet as _;
use craft::ui::fonts::EmbeddedFace;
use craft::ui::runtime::commands::CommandInput;
use craft::ui::runtime::env::{Env, WindowKey};
use craft::ui::runtime::frame::{FrameInput, FrameOutput};
use craft::ui::runtime::words::CommonWords;
use craft::ui::shell::app::ShellApp;
use craft::ui::shell::embed::CloseDecision;
use craft::ui::shell::{AppShell, Slot, SlotSize, WindowDialogs};

use crate::fonts::FontsView;
use crate::library::commands::{Commands, LibraryCommand};
use crate::library::{self, Library};
use crate::look::SuiteLook;
use crate::menus::Menus;
use crate::prefs::{self, Prefs};
use crate::remote::{FontsPanelWords, install_interface_fonts};
use crate::words::{self, LibraryWords};

/// craft-fonts' interface faces (build.rs); empty unless built with `CRAFT_FONTS_DIR`.
static CRAFT_FONTS: &[EmbeddedFace] = include!(concat!(env!("OUT_DIR"), "/craft_fonts.rs"));

/// What the window shows. The shell hands it to each region it lays out.
pub struct Views {
    fonts: FontsView,
    library: Library,
}

/// The app `run` drives.
pub struct FontCraft {
    ctx: Context,
    host: Arc<Host>,
    settings: SharedSettings<Prefs>,
    look: SuiteLook,
    direction: Direction,
    /// The native folder picker, which runs on the main thread.
    panels: FilePanels,
    views: Views,
    /// The library commands' states, handed to the runtime each frame.
    commands: Commands,
    menus: Menus,
}

impl FontCraft {
    /// Builds the app on `ctx`, where the runtime is installed already.
    pub fn new(ctx: &Context) -> Self {
        let settings = prefs::open();
        let i18n = Arc::new(words::catalogs());
        let app = AppInfo { id: prefs::SETTINGS_ID, name: crate::NAME, version: env!("CARGO_PKG_VERSION") };
        // The language is the system's, among the ones the catalogs offer.
        let wake = ctx.clone();
        let (files, panels) = FileService::new(Wake::new(move || wake.request_repaint()));
        let lang = i18n.system_lang();
        let host = Host::builder(app)
            .i18n(Arc::clone(&i18n))
            .lang(lang)
            .commands(Arc::new(KeymapCommands::new(Arc::clone(&i18n), lang)))
            .settings(Arc::new(settings.clone()))
            .jobs(Arc::new(ThreadJobs))
            .files(Arc::new(files))
            .build();
        let language = host.language_code().to_owned();
        let direction = if i18n.rtl(host.lang()) { Direction::Rtl } else { Direction::Ltr };
        install_interface_fonts(ctx, &language, CRAFT_FONTS);
        let fonts = FontsView::new(ctx, &language);
        let mut library = Library::new(ctx, &language, settings.clone());
        library.set_collections(fonts.collections());
        library.set_class_hints(fonts.class_hints());
        FontCraft {
            ctx: ctx.clone(),
            host: Arc::new(host),
            settings,
            look: SuiteLook::open(ctx),
            direction,
            panels,
            views: Views { fonts, library },
            commands: Commands::default(),
            menus: Menus::new(i18n, lang),
        }
    }
}

impl ShellApp for FontCraft {
    fn frame_input(&mut self) -> FrameInput {
        let root = self.look.root(&self.ctx).clone().direction(self.direction);
        let root = self.views.library.wheel_root(&self.ctx, root);
        FrameInput::new(root).host(Arc::clone(&self.host)).commands(CommandInput::new().states(self.commands.states()))
    }

    fn output(&mut self, output: FrameOutput) {
        for fired in output.fired {
            if let Some(command) = LibraryCommand::from_ref(&fired.command) {
                self.views.library.run(&self.ctx, command, fired.source);
            }
        }
    }

    fn tick(&mut self, now: Instant) -> Option<Instant> {
        let tick = self.settings.lock().tick(now);
        if let SaveStatus::Failed(e) = &tick.status {
            log::warn!("settings not saved: {e}");
        }
        let library = self.views.library.tick(now);
        match (tick.next_deadline, library) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn close_requested(&mut self) -> CloseDecision {
        if let Err(e) = self.settings.lock().flush() {
            log::warn!("settings not saved: {e}");
        }
        self.views.library.flush();
        let deactivate = self.settings.lock().get().activation.deactivate_on_quit;
        self.views.library.quit(deactivate);
        CloseDecision::Close
    }

    fn ui(&mut self, ui: &mut Ui) {
        let env = Env::of(ui);
        let fonts = env.words::<FontsPanelWords>().panel.clone();
        let words = env.words::<LibraryWords>().clone();
        let cancel = env.words::<CommonWords>().cancel.clone();
        let focused = ui.ctx().input(|input| input.focused);
        self.views.library.sync(focused);
        self.menus.frame(ui);
        let settings = &self.settings;
        let menus = &self.menus;
        AppShell::new(WindowKey::main())
            .top(Slot::new("menu").size(SlotSize::Content).visible(menus.drawn()), |_| None, |ui, _, _: &mut Views| menus.show(ui))
            .top(Slot::new("top").size(SlotSize::OptionsBar), |_| None, |ui, _, views: &mut Views| library::topbar::show(ui, &mut views.library))
            .body_label(fonts)
            .body(|ui, _, views: &mut Views| {
                library::toolbar::over_bottom_bar(
                    ui,
                    settings,
                    views,
                    |views| &mut views.library,
                    |ui, views| {
                        views.library.release_held_details(ui.ctx());
                        let shown = views.library.fit_panes(ui);
                        library::layout::panes(
                            ui,
                            settings,
                            shown,
                            views,
                            |ui, views| library::sidebar::show(ui, &mut views.library),
                            |ui, views| library::view::show(ui, &mut views.library, &mut views.fonts),
                            |ui, views| library::details::show(ui, &mut views.library),
                        );
                    },
                );
            })
            .show(ui, &mut self.views);
        self.views.library.save_view();
        self.views.library.announce_activation(ui.ctx(), &words, env.format());
        crate::settings::show(ui, &mut self.views.library, &self.settings, &mut self.look, &mut self.views.fonts);
        self.commands.update(&self.views.library, &words);
        let library = &mut self.views.library;
        let (host, panels) = (&self.host, &mut self.panels);
        WindowDialogs::of(ui.ctx(), &WindowKey::main()).with(|dialogs| {
            library.act(host, dialogs, &words, &cancel, env.format());
            // ShellApp gives no window handle, so the panels show free-standing.
            panels.pump_with(dialogs, None::<&eframe::Frame>);
        });
    }
}
