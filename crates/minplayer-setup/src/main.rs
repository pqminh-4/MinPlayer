//! **MinPlayer MinSetup v4** — Pure Rust GPUI Split-Hero SFX Installer & Clean Uninstaller.
//!
//! 100% Pure Rust GPUI 0.3 (`minstudio_gpui::setup_shell` + `MinLogo v2.0` + `AetherButton` v4.1).
//! Zero WebView2 · Zero Tauri · Zero UAC Per-User Installation with Ed25519 signature verification
//! and 12-format Windows Open With media registration.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod installer;

use crate::installer::{
    APP_VERSION, InstallOptions, ProgressUpdate, decode_embedded_public_key, default_install_dir,
    detect_existing_install, execute_clean_uninstall, execute_full_install, format_gb,
    get_free_disk_bytes, has_embedded_payload, launch_installed_app,
};
use minstudio_gpui::button::{Button, ButtonVariants};
use minstudio_gpui::fonts::{FONT_DISPLAY, FONT_MONO, FONT_UI, load_minstudio_fonts};
use minstudio_gpui::gpui_kit::{
    self, AppContext, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, size,
    component::StyledExt,
};
use minstudio_gpui::{
    AetherTheme, AppId, BackdropPreference, BackdropStatus, MinSetupAppSpec, PillTone,
    SetupInstallScope, SetupWizardStep, ThemeMode, aether_ambient_backdrop, aether_card,
    aether_pill, aether_progress_bar, aether_statusbar, aether_titlebar, aether_window_options,
    app_logo_png_bytes, apply_gpui_theme, apply_window_backdrop, render_setup_hero_panel,
    specular_top_rim,
};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

struct MinPlayerSetupView {
    theme_mode: ThemeMode,
    backdrop_pref: BackdropPreference,
    backdrop_status: BackdropStatus,
    english: bool,
    step: SetupWizardStep,
    scope: SetupInstallScope,
    install_dir: String,
    initial_folder: Option<String>,
    existing_version: Option<String>,
    free_disk_bytes: u64,

    // Real Windows 11 integration toggles
    create_desktop_shortcut: bool,
    start_with_windows: bool,
    register_open_with: bool,
    launch_after_install: bool,
    remove_user_data: bool,

    // Live install/uninstall worker state
    progress: f32,
    status_line: String,
    logs: Vec<String>,
    error_message: Option<String>,
    rx: Option<Receiver<ProgressUpdate>>,
    folder_rx: Option<Receiver<(bool, Option<String>)>>,
    rt: tokio::runtime::Runtime,
}

impl MinPlayerSetupView {
    fn new(uninstall_mode: bool, english: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        load_minstudio_fonts(cx);
        let theme_mode = ThemeMode::VisionGlass;
        let backdrop_pref = BackdropPreference::default();
        let backdrop_status = apply_window_backdrop(theme_mode, backdrop_pref, window);
        let t = AetherTheme::resolve(AppId::MinPlayer, theme_mode, None, backdrop_status);
        apply_gpui_theme(&t, Some(window), cx);

        let (existing_version, existing_dir) = detect_existing_install();
        let install_dir = existing_dir
            .unwrap_or_else(|| default_install_dir().to_string_lossy().to_string());
        let free_disk_bytes = get_free_disk_bytes(&install_dir);

        let step = if uninstall_mode {
            SetupWizardStep::UninstallConfirm
        } else {
            SetupWizardStep::Welcome
        };

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("setup tokio runtime");

        // Poll worker progress channel at 60ms while installing/uninstalling
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                let ok = cx.update(|window, cx| {
                    let _ = this.update(cx, |view, cx| {
                        if view.poll_worker() {
                            cx.notify();
                            window.refresh();
                        }
                    });
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            theme_mode,
            backdrop_pref,
            backdrop_status,
            english,
            step,
            scope: SetupInstallScope::CurrentUser,
            install_dir,
            initial_folder: None,
            existing_version,
            free_disk_bytes,
            create_desktop_shortcut: true,
            start_with_windows: false,
            register_open_with: true,
            launch_after_install: true,
            remove_user_data: false,
            progress: 0.0,
            status_line: String::new(),
            logs: Vec::new(),
            error_message: None,
            rx: None,
            folder_rx: None,
            rt,
        }
    }

    fn theme(&self) -> AetherTheme {
        AetherTheme::resolve(AppId::MinPlayer, self.theme_mode, None, self.backdrop_status)
    }

    fn poll_worker(&mut self) -> bool {
        let mut changed = false;
        let mut finished = false;
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                changed = true;
                self.progress = ev.percent.clamp(0.0, 1.0);
                if !ev.message.is_empty() {
                    self.status_line = ev.message.clone();
                    if self.logs.last().map(String::as_str) != Some(ev.message.as_str()) {
                        self.logs.push(ev.message);
                    }
                }
                if let Some(err) = ev.error {
                    self.error_message = Some(err);
                    finished = true;
                    self.step = if self.step.is_uninstall_flow() {
                        SetupWizardStep::UninstallConfirm
                    } else {
                        SetupWizardStep::Welcome
                    };
                } else if ev.done {
                    finished = true;
                    if self.step.is_uninstall_flow() {
                        self.step = SetupWizardStep::UninstallComplete;
                    } else {
                        self.step = SetupWizardStep::Complete;
                        if self.launch_after_install
                            && let Err(e) = launch_installed_app(&self.install_dir)
                        {
                            self.error_message = Some(e);
                        }
                    }
                }
            }
        }
        if finished {
            self.rx = None;
        }
        let mut folder_done = false;
        if let Some(frx) = &self.folder_rx {
            while let Ok((is_install_dir, chosen)) = frx.try_recv() {
                folder_done = true;
                if let Some(path) = chosen {
                    changed = true;
                    if is_install_dir {
                        self.install_dir = path;
                        self.free_disk_bytes = get_free_disk_bytes(&self.install_dir);
                    } else {
                        self.initial_folder = Some(path);
                    }
                }
            }
        }
        if folder_done {
            self.folder_rx = None;
        }
        changed
    }

    fn theme_seed_key(&self) -> &'static str {
        match self.theme_mode {
            ThemeMode::VisionGlass => "vision-glass",
            ThemeMode::VisionGlassLight => "vision-light",
            ThemeMode::ObsidianAurora => "obsidian",
            ThemeMode::LuminousPearl => "luminous-pearl",
            ThemeMode::OpticalLite => "optical-lite",
        }
    }

    fn start_install(&mut self) {
        self.step = SetupWizardStep::Installing;
        self.progress = 0.05;
        self.error_message = None;
        self.logs.clear();
        self.status_line = if self.english {
            "Preparing MinPlayer v4 installation...".into()
        } else {
            "Đang khởi tạo cài đặt MinPlayer v4...".into()
        };
        self.logs.push(self.status_line.clone());

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let opts = InstallOptions {
            install_dir: self.install_dir.clone(),
            create_desktop_shortcut: self.create_desktop_shortcut,
            start_with_windows: self.start_with_windows,
            register_open_with: self.register_open_with,
            launch_after_install: self.launch_after_install,
            theme: self.theme_seed_key().into(),
            language: if self.english { "en".into() } else { "vi".into() },
            initial_folder: self.initial_folder.clone(),
        };
        let english = self.english;
        self.rt.spawn(async move {
            let tx_err = tx.clone();
            if let Err(err) = execute_full_install(tx, opts, english).await {
                let _ = tx_err.send(ProgressUpdate {
                    percent: 0.0,
                    message: err.clone(),
                    done: false,
                    error: Some(err),
                });
            }
        });
    }

    fn start_uninstall(&mut self) {
        self.step = SetupWizardStep::Uninstalling;
        self.progress = 0.1;
        self.error_message = None;
        self.logs.clear();
        self.status_line = if self.english {
            "Removing MinPlayer binaries, shortcuts & registry keys...".into()
        } else {
            "Đang gỡ cài đặt sạch MinPlayer, lối tắt & khóa Registry...".into()
        };
        self.logs.push(self.status_line.clone());

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let dir = self.install_dir.clone();
        let wipe_data = self.remove_user_data;
        let english = self.english;
        self.rt.spawn(async move {
            let tx_err = tx.clone();
            if let Err(err) = execute_clean_uninstall(tx, dir, wipe_data, english).await {
                let _ = tx_err.send(ProgressUpdate {
                    percent: 0.0,
                    message: err.clone(),
                    done: false,
                    error: Some(err),
                });
            }
        });
    }

    fn pick_folder_async(&mut self, is_install_dir: bool) {
        let title = if is_install_dir {
            if self.english {
                "Choose MinPlayer Install Folder"
            } else {
                "Chọn thư mục cài đặt MinPlayer"
            }
        } else if self.english {
            "Choose Initial Music / Video Folder (Optional)"
        } else {
            "Chọn thư mục Nhạc / Phim quét lần đầu (Tùy chọn)"
        };
        let (tx, rx) = mpsc::channel();
        self.folder_rx = Some(rx);
        self.rt.spawn(async move {
            let chosen = rfd::AsyncFileDialog::new()
                .set_title(title)
                .pick_folder()
                .await
                .map(|h| h.path().to_string_lossy().to_string());
            let _ = tx.send((is_install_dir, chosen));
        });
    }

    fn checkbox_row(
        id: &'static str,
        t: &AetherTheme,
        checked: bool,
        title: &'static str,
        subtitle: &'static str,
        on_toggle: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .px_2p5()
            .py_2()
            .rounded(px(8.0))
            .bg(if checked { t.accent_soft } else { t.inset_bg })
            .border_1()
            .border_color(if checked { t.accent_border } else { t.divider })
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_2p5()
            .on_click(cx.listener(move |this, _, _, cx| {
                on_toggle(this, cx);
                cx.notify();
            }))
            .child(
                div()
                    .w(px(16.0))
                    .h(px(16.0))
                    .flex_shrink_0()
                    .rounded(px(4.0))
                    .bg(if checked { t.accent_from } else { t.card_bg })
                    .border_1()
                    .border_color(if checked { t.accent_from } else { t.border_strong })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .font_bold()
                    .text_color(t.cta_ink)
                    .child(if checked { "✓" } else { "" }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(t.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(subtitle),
                    ),
            )
    }
}

impl Render for MinPlayerSetupView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme();
        let en = self.english;
        let spec = MinSetupAppSpec::for_app(AppId::MinPlayer);
        let mut branding = spec.to_branding(en);
        branding.version = SharedString::from(format!("v{APP_VERSION}"));
        branding.package_size_label = SharedString::from(if has_embedded_payload() {
            "Offline SFX (Zero-UAC)"
        } else {
            "Online Verified (Ed25519)"
        });

        let hero_progress = match self.step {
            SetupWizardStep::Installing | SetupWizardStep::Uninstalling => Some(self.progress),
            SetupWizardStep::Complete | SetupWizardStep::UninstallComplete => Some(1.0),
            _ => None,
        };

        let right_panel = match self.step {
            SetupWizardStep::Welcome => div()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_5()
                .flex()
                .flex_col()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .font_family(FONT_DISPLAY)
                                        .font_bold()
                                        .text_lg()
                                        .child(if en {
                                            "Install MinPlayer v4 (Pure Rust GPUI)"
                                        } else {
                                            "Cài đặt MinPlayer v4 (Thuần Rust GPUI)"
                                        }),
                                )
                                .children(self.existing_version.clone().map(|v| {
                                    aether_pill(
                                        &t,
                                        format!(
                                            "{} v{v}",
                                            if en { "Upgrade from" } else { "Nâng cấp từ" }
                                        ),
                                        PillTone::Accent,
                                    )
                                })),
                        )
                        // Install directory card
                        .child(
                            aether_card(&t)
                                .p_3()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_semibold()
                                                .text_color(t.text_secondary)
                                                .child(if en {
                                                    "Installation Folder (Per-User · Zero UAC)"
                                                } else {
                                                    "Thư mục cài đặt (Per-User · Không hỏi UAC)"
                                                }),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.5))
                                                .text_color(t.ok)
                                                .child(format!(
                                                    "{}: {}",
                                                    if en { "Free" } else { "Còn trống" },
                                                    format_gb(self.free_disk_bytes)
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .px_2p5()
                                                .py_1p5()
                                                .rounded(px(6.0))
                                                .bg(t.inset_bg)
                                                .border_1()
                                                .border_color(t.divider)
                                                .font_family(FONT_MONO)
                                                .text_xs()
                                                .text_color(t.text_primary)
                                                .truncate()
                                                .child(self.install_dir.clone()),
                                        )
                                        .child(
                                            Button::new("setup-browse")
                                                .label(if en { "Browse…" } else { "Chọn…" })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.pick_folder_async(true);
                                                    cx.notify();
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .pt_1()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(t.text_muted)
                                                .child(if en {
                                                    "Initial Media:"
                                                } else {
                                                    "Thư mục Media:"
                                                }),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .px_2()
                                                .py_1()
                                                .rounded(px(6.0))
                                                .bg(t.inset_bg)
                                                .border_1()
                                                .border_color(t.divider)
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.5))
                                                .text_color(if self.initial_folder.is_some() {
                                                    t.text_primary
                                                } else {
                                                    t.text_muted
                                                })
                                                .truncate()
                                                .child(
                                                    self.initial_folder.clone().unwrap_or_else(
                                                        || {
                                                            if en {
                                                                "Optional — auto-scan on first launch"
                                                                    .into()
                                                            } else {
                                                                "Tùy chọn — tự quét khi mở app lần đầu"
                                                                    .into()
                                                            }
                                                        },
                                                    ),
                                                ),
                                        )
                                        .child(
                                            Button::new("setup-browse-media")
                                                .xsmall()
                                                .label(if en { "Pick…" } else { "Chọn…" })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.pick_folder_async(false);
                                                    cx.notify();
                                                })),
                                        )
                                        .children(self.initial_folder.as_ref().map(|_| {
                                            Button::new("setup-clear-media")
                                                .xsmall()
                                                .compact()
                                                .label("×")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.initial_folder = None;
                                                    cx.notify();
                                                }))
                                        })),
                                ),
                        )
                        // Compact Windows 11 Integration Card
                        .child(
                            aether_card(&t)
                                .p_3()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(t.text_secondary)
                                        .child(if en {
                                            "Windows 11 Integrations"
                                        } else {
                                            "Tích hợp Windows 11"
                                        }),
                                )
                                .child(Self::checkbox_row(
                                    "chk-shortcut",
                                    &t,
                                    self.create_desktop_shortcut,
                                    if en {
                                        "Create Desktop & Start Menu shortcuts"
                                    } else {
                                        "Tạo lối tắt Desktop & Start Menu"
                                    },
                                    if en {
                                        "Pin MinPlayer v4 with official MinLogo v2.0 icon."
                                    } else {
                                        "Ghim lối tắt MinPlayer v4 với biểu tượng chính thức MinLogo v2.0."
                                    },
                                    |this, _| {
                                        this.create_desktop_shortcut = !this.create_desktop_shortcut
                                    },
                                    cx,
                                ))
                                .child(Self::checkbox_row(
                                    "chk-openwith",
                                    &t,
                                    self.register_open_with,
                                    if en {
                                        "Register Windows Open With (12 Audio/Video formats)"
                                    } else {
                                        "Đăng ký Windows Open With (12 định dạng Âm thanh & Video)"
                                    },
                                    if en {
                                        "FLAC, MP3, WAV, OPUS, M4A, MKV, MP4, WebM, MOV, AVI (HKCU, zero UAC)."
                                    } else {
                                        "FLAC, MP3, WAV, OPUS, M4A, MKV, MP4, WebM, MOV, AVI (HKCU, không cần UAC)."
                                    },
                                    |this, _| this.register_open_with = !this.register_open_with,
                                    cx,
                                ))
                                .child(Self::checkbox_row(
                                    "chk-autostart",
                                    &t,
                                    self.start_with_windows,
                                    if en {
                                        "Launch MinPlayer at Windows startup"
                                    } else {
                                        "Khởi động MinPlayer cùng Windows"
                                    },
                                    if en {
                                        "Register per-user HKCU Run key for instant resume."
                                    } else {
                                        "Đăng ký khóa HKCU Run không cần quyền Quản trị."
                                    },
                                    |this, _| this.start_with_windows = !this.start_with_windows,
                                    cx,
                                ))
                                .child(Self::checkbox_row(
                                    "chk-launch",
                                    &t,
                                    self.launch_after_install,
                                    if en {
                                        "Launch MinPlayer immediately after installation"
                                    } else {
                                        "Mở MinPlayer ngay sau khi cài đặt xong"
                                    },
                                    if en {
                                        "Opens Borealis Emerald Music & Cinema workspace."
                                    } else {
                                        "Mở thẳng không gian Borealis Emerald Music & Cinema."
                                    },
                                    |this, _| {
                                        this.launch_after_install = !this.launch_after_install
                                    },
                                    cx,
                                )),
                        )
                        .children(self.error_message.clone().map(|err| {
                            div()
                                .px_3()
                                .py_2()
                                .rounded(px(8.0))
                                .bg(t.danger_bg)
                                .border_1()
                                .border_color(t.danger)
                                .text_xs()
                                .text_color(t.danger)
                                .child(err)
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            Button::new("setup-to-uninst")
                                .label(if en { "Uninstall Mode" } else { "Gỡ cài đặt sạch" })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.step = SetupWizardStep::UninstallConfirm;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("setup-install-now")
                                .primary()
                                .large()
                                .label(if en {
                                    "Install MinPlayer Now"
                                } else {
                                    "Cài đặt MinPlayer ngay"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_install();
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element(),

            SetupWizardStep::Installing | SetupWizardStep::Uninstalling => div()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_5()
                .flex()
                .flex_col()
                .justify_center()
                .gap_3()
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .font_bold()
                        .text_lg()
                        .child(if self.step.is_uninstall_flow() {
                            if en {
                                "Clean Uninstalling MinPlayer..."
                            } else {
                                "Đang gỡ cài đặt sạch MinPlayer..."
                            }
                        } else if en {
                            "Installing MinPlayer v4..."
                        } else {
                            "Đang cài đặt MinPlayer v4..."
                        }),
                )
                .child(div().text_xs().text_color(t.accent_text).child(self.status_line.clone()))
                .child(aether_progress_bar(&t, self.progress, 8.0))
                .child(
                    aether_card(&t)
                        .p_3()
                        .bg(t.inset_bg)
                        .gap_1()
                        .children(self.logs.iter().rev().take(6).rev().map(|line| {
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.5))
                                .text_color(t.text_secondary)
                                .child(format!("› {line}"))
                        })),
                )
                .into_any_element(),

            SetupWizardStep::Complete => div()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_5()
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(aether_pill(
                            &t,
                            if en { "Installation Complete" } else { "Cài đặt hoàn tất" },
                            PillTone::Ok,
                        ))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_xl()
                                .child(if en {
                                    "MinPlayer v4 is ready!"
                                } else {
                                    "MinPlayer v4 đã sẵn sàng!"
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(format!(
                                    "{}: {}",
                                    if en { "Installed to" } else { "Đã cài đặt tại" },
                                    self.install_dir
                                )),
                        )
                        .children(self.error_message.clone().map(|err| {
                            div()
                                .px_3()
                                .py_2()
                                .rounded(px(8.0))
                                .bg(t.danger_bg)
                                .border_1()
                                .border_color(t.danger)
                                .text_xs()
                                .text_color(t.danger)
                                .child(err)
                        })),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("setup-close")
                                .label(if en { "Close" } else { "Đóng" })
                                .on_click(|_, window, _| window.remove_window()),
                        )
                        .child(
                            Button::new("setup-launch-now")
                                .primary()
                                .large()
                                .label(if en {
                                    "Launch MinPlayer"
                                } else {
                                    "Mở MinPlayer ngay"
                                })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    match launch_installed_app(&this.install_dir) {
                                        Ok(()) => window.remove_window(),
                                        Err(e) => {
                                            this.error_message = Some(e);
                                            cx.notify();
                                        }
                                    }
                                })),
                        ),
                )
                .into_any_element(),

            SetupWizardStep::UninstallConfirm => div()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_5()
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_lg()
                                .child(if en {
                                    "Clean Uninstall MinPlayer"
                                } else {
                                    "Gỡ cài đặt sạch MinPlayer"
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(t.text_secondary)
                                .child(format!(
                                    "{}: {}",
                                    if en { "Target folder" } else { "Thư mục mục tiêu" },
                                    self.install_dir
                                )),
                        )
                        .child(Self::checkbox_row(
                            "chk-wipe-data",
                            &t,
                            self.remove_user_data,
                            if en {
                                "Also remove library database & user settings"
                            } else {
                                "Xóa luôn thư viện SQLite & cài đặt người dùng"
                            },
                            if en {
                                "Uncheck to keep playlists and settings for future reinstalls."
                            } else {
                                "Bỏ chọn nếu muốn giữ lại danh sách phát và cài đặt khi cài lại."
                            },
                            |this, _| this.remove_user_data = !this.remove_user_data,
                            cx,
                        ))
                        .children(self.error_message.clone().map(|err| {
                            div()
                                .px_3()
                                .py_2()
                                .rounded(px(8.0))
                                .bg(t.danger_bg)
                                .border_1()
                                .border_color(t.danger)
                                .text_xs()
                                .text_color(t.danger)
                                .child(err)
                        })),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(
                            Button::new("uninst-back")
                                .label(if en { "Back to Install" } else { "Quay lại cài đặt" })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.step = SetupWizardStep::Welcome;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("uninst-confirm")
                                .danger()
                                .large()
                                .label(if en {
                                    "Uninstall Cleanly"
                                } else {
                                    "Gỡ cài đặt sạch"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_uninstall();
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element(),

            SetupWizardStep::UninstallComplete => div()
                .flex_1()
                .min_w_0()
                .h_full()
                .p_5()
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(aether_pill(
                            &t,
                            if en { "Cleanly Removed" } else { "Đã gỡ sạch" },
                            PillTone::Ok,
                        ))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .font_bold()
                                .text_xl()
                                .child(if en {
                                    "MinPlayer has been cleanly removed."
                                } else {
                                    "Đã gỡ cài đặt sạch MinPlayer."
                                }),
                        ),
                )
                .child(
                    div().flex().justify_end().child(
                        Button::new("uninst-done-close")
                            .primary()
                            .label(if en { "Finish" } else { "Hoàn tất" })
                            .on_click(|_, window, _| window.remove_window()),
                    ),
                )
                .into_any_element(),
        };

        div()
            .relative()
            .size_full()
            .bg(t.shell_bg)
            .text_color(t.text_primary)
            .font_family(FONT_UI)
            .flex()
            .flex_col()
            .child(aether_ambient_backdrop(&t))
            .child(specular_top_rim(&t))
            .child(aether_titlebar(
                &t,
                "MinPlayer Setup",
                format!("v{APP_VERSION} GPUI"),
                div().flex().items_center().gap_1p5().child(aether_pill(
                    &t,
                    if has_embedded_payload() {
                        "Offline 1-File SFX"
                    } else {
                        "Ed25519 Verified"
                    },
                    PillTone::Ok,
                )),
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("setup-theme")
                            .label(self.theme_mode.short_label())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.theme_mode = this.theme_mode.next();
                                this.backdrop_status = apply_window_backdrop(
                                    this.theme_mode,
                                    this.backdrop_pref,
                                    window,
                                );
                                let t = this.theme();
                                apply_gpui_theme(&t, Some(window), cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("setup-lang")
                            .label(if en { "EN" } else { "VI" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.english = !this.english;
                                cx.notify();
                            })),
                    ),
            ))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .overflow_hidden()
                    .child(render_setup_hero_panel(
                        &t,
                        &branding,
                        Some(self.step),
                        Some(self.scope),
                        hero_progress,
                        en,
                    ))
                    .child(right_panel),
            )
            .child(aether_statusbar(
                &t,
                "MinSetup v4 · Pure Rust GPUI DirectX 11 · Zero WebView2 · Zero UAC",
                format!("MinPlayer v{APP_VERSION} · {}", self.theme_mode.short_label()),
            ))
    }
}

fn attach_parent_console_for_cli() {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn run_smoke_test() {
    assert!(!app_logo_png_bytes(AppId::MinPlayer).is_empty());
    assert!(decode_embedded_public_key().is_ok());
    let spec = MinSetupAppSpec::for_app(AppId::MinPlayer);
    assert_eq!(spec.app_name, "MinPlayer");
    println!(
        "MinPlayerSetup v{APP_VERSION} Pure Rust GPUI smoke-test OK (embedded_payload={}).",
        has_embedded_payload()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--smoke-test") {
        attach_parent_console_for_cli();
        run_smoke_test();
        return;
    }
    let uninstall = args.iter().any(|a| a == "--uninstall");
    let english = args.iter().any(|a| a == "--en" || a == "--lang=en");

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let bounds = Bounds::centered(None, size(px(920.0), px(610.0)), cx);
            let options = aether_window_options(
                "MinPlayer Setup v4 · MinSetup GPUI",
                bounds,
                Some(size(px(820.0), px(560.0))),
                ThemeMode::VisionGlass,
            );
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| MinPlayerSetupView::new(uninstall, english, window, cx))
            })
            .detach();
        });
}
