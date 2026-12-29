//! Native file and folder dialog orchestration for the Slint event loop.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::ComponentHandle;

use crate::MainWindow;
use crate::controller::{DesktopController, OpenProjectDialogAction, SaveProjectDialogAction};
use crate::dialogs::{
    self, DesktopDialogs, MultiFileDialogResult, OpenFileDialogResult, SaveFileDialogResult,
};
use crate::ui_bridge::sync::{pull_forms_from_ui, sync_state_to_ui};

type SaveDialogCompletion = Box<dyn FnOnce(SaveFileDialogResult)>;
type MultiWavDialogCompletion = Box<dyn FnOnce(MultiFileDialogResult)>;

thread_local! {
    static PENDING_SAVE_COMPLETION: RefCell<Option<SaveDialogCompletion>> = const { RefCell::new(None) };
    static PENDING_MULTI_WAV_COMPLETION: RefCell<Option<MultiWavDialogCompletion>> = const { RefCell::new(None) };
}

pub(crate) fn clear_pending_dialog_completions() {
    let _ = PENDING_SAVE_COMPLETION.with_borrow_mut(Option::take);
    let _ = PENDING_MULTI_WAV_COMPLETION.with_borrow_mut(Option::take);
}

pub(super) fn run_folder_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
    resolve_initial_dir: fn(&DesktopController) -> Option<std::path::PathBuf>,
    pick_folder: fn(&dyn DesktopDialogs, Option<&Path>) -> dialogs::FolderDialogResult,
    apply_result: fn(&mut DesktopController, dialogs::FolderDialogResult),
) {
    if dialog_open.swap(true, Ordering::AcqRel) {
        return;
    }
    let _dialog_guard = core::mem::DropGuard::new(Arc::clone(dialog_open), |flag| {
        flag.store(false, Ordering::Release);
    });
    let Some(ui) = ui_weak.upgrade() else {
        return;
    };
    let initial_dir = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        resolve_initial_dir(&c)
    };

    let result = pick_folder(&dialogs::SystemDialogs, initial_dir.as_deref());

    if let Some(ui) = ui_weak.upgrade() {
        let mut c = ctrl_ref.borrow_mut();
        apply_result(&mut c, result);
        sync_state_to_ui(&ui, &mut c);
    }
}

pub(super) fn run_open_project_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
    prepare: fn(&DesktopController) -> OpenProjectDialogAction,
) {
    if dialog_open.swap(true, Ordering::AcqRel) {
        return;
    }
    let _dialog_guard = core::mem::DropGuard::new(Arc::clone(dialog_open), |flag| {
        flag.store(false, Ordering::Release);
    });
    let Some(ui) = ui_weak.upgrade() else {
        return;
    };
    let initial_path = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        match prepare(&c) {
            OpenProjectDialogAction::PromptDialog { initial_path } => initial_path,
            OpenProjectDialogAction::OpenDirectly(cleaned) => {
                let _ = c.request_open_project(Some(cleaned));
                sync_state_to_ui(&ui, &mut c);
                return;
            }
        }
    };

    let result = dialogs::SystemDialogs.pick_open_studio_project(&initial_path);

    if let Some(ui) = ui_weak.upgrade() {
        let mut c = ctrl_ref.borrow_mut();
        c.apply_open_project_dialog_result(result);
        sync_state_to_ui(&ui, &mut c);
    }
}

pub(super) fn run_open_wav_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
    apply_result: fn(&mut DesktopController, OpenFileDialogResult),
) {
    if dialog_open.swap(true, Ordering::AcqRel) {
        return;
    }
    let _dialog_guard = core::mem::DropGuard::new(Arc::clone(dialog_open), |flag| {
        flag.store(false, Ordering::Release);
    });
    let Some(ui) = ui_weak.upgrade() else {
        return;
    };
    let initial_dir = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        c.open_wav_initial_dir()
    };

    let result = dialogs::SystemDialogs.pick_open_wav_file(initial_dir.as_deref());

    if let Some(ui) = ui_weak.upgrade() {
        let mut c = ctrl_ref.borrow_mut();
        apply_result(&mut c, result);
        sync_state_to_ui(&ui, &mut c);
    }
}

fn spawn_save_dialog_worker(
    worker_dialog_open: Arc<AtomicBool>,
    worker_initial_path: String,
    worker_project_name: String,
    owner_hwnd: Option<isize>,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("scenegrid-save-dialog".to_string())
        .spawn(move || {
            let worker_guard = core::mem::DropGuard::new(worker_dialog_open, |flag| {
                flag.store(false, Ordering::Release);
            });
            let result = dialogs::pick_save_studio_project_with_owner(
                &worker_initial_path,
                &worker_project_name,
                owner_hwnd,
            );
            let queued = slint::invoke_from_event_loop(move || {
                if let Some(finish) = PENDING_SAVE_COMPLETION.with_borrow_mut(Option::take) {
                    finish(result);
                }
            });
            if queued.is_ok() {
                let _ = core::mem::DropGuard::dismiss(worker_guard);
            }
        })
}

pub(super) fn run_save_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
    prepare: fn(&DesktopController) -> SaveProjectDialogAction,
    save_directly: fn(&mut DesktopController, &str) -> bool,
    apply_result: fn(&mut DesktopController, SaveFileDialogResult) -> bool,
) -> bool {
    if dialog_open.load(Ordering::Acquire) {
        return false;
    }
    let Some(ui) = ui_weak.upgrade() else {
        return false;
    };
    let (initial_path, default_project_name) = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        match prepare(&c) {
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name,
            } => (initial_path, default_project_name),
            SaveProjectDialogAction::SaveDirectly(cleaned) => {
                let should_hide = save_directly(&mut c, &cleaned);
                sync_state_to_ui(&ui, &mut c);
                return should_hide;
            }
        }
    };

    let owner_hwnd = dialogs::capture_dialog_owner_hwnd();
    dialog_open.store(true, Ordering::Release);

    let completion_ui_weak = ui_weak.clone();
    let completion_ctrl_ref = Rc::clone(ctrl_ref);
    let completion_dialog_open = Arc::clone(dialog_open);
    PENDING_SAVE_COMPLETION.with_borrow_mut(|slot| {
        *slot = Some(Box::new(move |result: SaveFileDialogResult| {
            let _dialog_guard =
                core::mem::DropGuard::new(Arc::clone(&completion_dialog_open), |flag| {
                    flag.store(false, Ordering::Release);
                });
            let Some(ui) = completion_ui_weak.upgrade() else {
                return;
            };
            let should_hide = {
                let mut c = completion_ctrl_ref.borrow_mut();
                let hide = apply_result(&mut c, result);
                sync_state_to_ui(&ui, &mut c);
                hide
            };
            if should_hide {
                let _ = ui.hide();
            }
        }));
    });

    if let Err(err) = spawn_save_dialog_worker(
        Arc::clone(dialog_open),
        initial_path,
        default_project_name,
        owner_hwnd,
    ) {
        let _ = PENDING_SAVE_COMPLETION.with_borrow_mut(Option::take);
        dialog_open.store(false, Ordering::Release);
        if let Some(ui) = ui_weak.upgrade() {
            let mut c = ctrl_ref.borrow_mut();
            let _ = apply_result(
                &mut c,
                SaveFileDialogResult::Error(format!(
                    "Failed to launch Save As dialog thread: {err}"
                )),
            );
            sync_state_to_ui(&ui, &mut c);
        }
    }

    false
}

pub(super) fn run_batch_import_wavs_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
) {
    if dialog_open.load(Ordering::Acquire) {
        return;
    }
    let Some(ui) = ui_weak.upgrade() else {
        return;
    };
    let initial_dir = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        c.open_wav_initial_dir()
    };

    dialog_open.store(true, Ordering::Release);

    let completion_ui_weak = ui_weak.clone();
    let completion_ctrl_ref = Rc::clone(ctrl_ref);
    let completion_dialog_open = Arc::clone(dialog_open);
    PENDING_MULTI_WAV_COMPLETION.with_borrow_mut(|slot| {
        *slot = Some(Box::new(move |result: MultiFileDialogResult| {
            let _dialog_guard =
                core::mem::DropGuard::new(Arc::clone(&completion_dialog_open), |flag| {
                    flag.store(false, Ordering::Release);
                });
            let Some(ui) = completion_ui_weak.upgrade() else {
                return;
            };
            let mut c = completion_ctrl_ref.borrow_mut();
            c.complete_batch_wav_import(result);
            sync_state_to_ui(&ui, &mut c);
        }));
    });

    let worker_dialog_open = Arc::clone(dialog_open);
    let spawn_res = std::thread::Builder::new()
        .name("scenegrid-open-wavs-dialog".to_string())
        .spawn(move || {
            let worker_guard = core::mem::DropGuard::new(Arc::clone(&worker_dialog_open), |flag| {
                flag.store(false, Ordering::Release);
            });
            let result = dialogs::SystemDialogs.pick_open_wav_files(initial_dir.as_deref());
            let queued = slint::invoke_from_event_loop(move || {
                if let Some(finish) = PENDING_MULTI_WAV_COMPLETION.with_borrow_mut(Option::take) {
                    finish(result);
                }
            });
            if queued.is_ok() {
                let _ = core::mem::DropGuard::dismiss(worker_guard);
            }
        });

    if let Err(err) = spawn_res {
        let _ = PENDING_MULTI_WAV_COMPLETION.with_borrow_mut(Option::take);
        dialog_open.store(false, Ordering::Release);
        if let Some(ui) = ui_weak.upgrade() {
            let mut c = ctrl_ref.borrow_mut();
            c.complete_batch_wav_import(MultiFileDialogResult::Error(format!(
                "Failed to launch multi-WAV file dialog thread: {err}"
            )));
            sync_state_to_ui(&ui, &mut c);
        }
    }
}
