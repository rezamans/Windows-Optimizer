#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use engine::{backup, control, drivers, facts, history, icon, junk, memory, metrics, procs, repair, search, security, services, speed, sizes, startup, tasks, tweaks, users, who, win};

type Res<T> = Result<T, String>;

/// Checked by every command that changes something, so the interface cannot skip it.
fn may_change() -> Res<()> {
    if win::read_only() { Err("Your organization has made this app read-only".into()) } else { Ok(()) }
}

// Every command the interface can call. Nothing here runs elevated.
#[tauri::command(async)]
fn is_read_only() -> bool {
    win::read_only()
}
#[tauri::command(async)]
fn get_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
#[tauri::command(async)]
fn get_metrics() -> Res<metrics::Metrics> {
    metrics::read()
}
#[tauri::command(async)]
fn list_tweaks() -> Vec<tweaks::View> {
    tweaks::list()
}
#[tauri::command(async)]
fn apply_tweaks(ids: Vec<String>) -> Res<Vec<metrics::Change>> {
    may_change()?;
    let before = metrics::baseline()?;
    tweaks::apply(&ids, true)?;
    std::thread::sleep(std::time::Duration::from_secs(4));
    Ok(metrics::compare(&before, &metrics::baseline()?))
}
#[tauri::command(async)]
fn reset_tweak(id: String) -> Res<()> {
    may_change()?;
    tweaks::apply(&[id], false)
}
#[tauri::command(async)]
fn scan_junk() -> Res<Vec<junk::Item>> {
    junk::scan()
}
#[tauri::command(async)]
fn clean_junk(ids: Vec<String>) -> Res<junk::Cleaned> {
    may_change()?;
    junk::clean(&ids)
}
#[tauri::command(async)]
fn list_startup() -> Res<Vec<startup::Item>> {
    startup::list()
}
#[tauri::command(async)]
fn set_startup(id: String, on: bool) -> Res<()> {
    may_change()?;
    startup::set(&id, on)
}
#[tauri::command(async)]
fn list_processes() -> Res<Vec<procs::Item>> {
    procs::list()
}
#[tauri::command(async)]
fn process_detail(pid: u32, started: u64) -> Res<procs::Detail> {
    procs::detail(pid, started)
}
#[tauri::command(async)]
fn uninstall_app(id: String) -> Res<()> {
    may_change()?;
    facts::uninstall(&id)
}
#[tauri::command(async)]
fn user_step(sid: String, step: String) -> Res<()> {
    may_change()?;
    users::run(&sid, &step)
}
#[tauri::command(async)]
fn add_user(name: String) -> Res<()> {
    may_change()?;
    users::add(&name)
}
#[tauri::command(async)]
fn remove_profile(sid: String) -> Res<()> {
    may_change()?;
    users::remove_profile(&sid)
}
#[tauri::command(async)]
fn pick_folder(save: bool) -> Option<String> {
    backup::pick(if save { "Choose where the backup is saved" } else { "Choose a folder to measure" })
}
#[tauri::command(async)]
fn backup_profile(sid: String, folder: String) -> Res<backup::Done> {
    may_change()?;
    backup::run(&sid, &folder)
}
#[tauri::command(async)]
fn install_drivers(ids: Vec<String>) -> Res<bool> {
    may_change()?;
    drivers::install(&ids)
}
#[tauri::command(async)]
fn search_catalog(hw: String) -> Res<()> {
    drivers::search_catalog(&hw)
}
#[tauri::command(async)]
fn open_tool(name: String) -> Res<()> {
    may_change()?;
    facts::open_tool(&name)
}
#[tauri::command(async)]
fn size_start(path: String) -> Res<()> {
    sizes::start(&path)
}
#[tauri::command(async)]
fn size_stop() {
    sizes::stop()
}
#[tauri::command(async)]
fn size_state() -> Option<sizes::State> {
    sizes::state()
}
#[tauri::command(async)]
fn size_view(id: u32) -> Res<sizes::View> {
    sizes::view(id)
}
#[tauri::command(async)]
fn size_biggest() -> Res<Vec<sizes::Item>> {
    sizes::biggest()
}
#[tauri::command(async)]
fn size_show(id: u32, file: String) -> Res<()> {
    sizes::show(id, &file)
}
#[tauri::command(async)]
fn get_memory() -> Res<memory::State> {
    memory::state()
}
#[tauri::command(async)]
fn free_memory(auto: bool) -> Res<memory::Freed> {
    may_change()?;
    memory::free(auto)
}
/// A Windows notification, for when the app is not in front. A click on it opens the app and its list of what can help.
#[tauri::command(async)]
fn warn_load(app: tauri::AppHandle, memory: bool, percent: u8) -> Res<()> {
    use tauri::Manager;
    use tauri_winrt_notification::{Error, Toast};
    let w = app.get_webview_window("main").ok_or("The window is gone")?;
    let _ = w.request_user_attention(Some(tauri::UserAttentionType::Informational));
    let title = if memory { format!("Memory is {}% full", percent.min(100)) } else { format!("The processor is at {}%", percent.min(100)) };
    // Set on the Start menu shortcut by the installer; Windows shows notifications only for such a name.
    Toast::new(&app.config().identifier)
        .title(&title)
        .text1("Click to see which apps can be closed or slowed down.")
        .on_activated(move |_| {
            let _ = w.unminimize();
            let _ = w.set_focus();
            let _ = w.eval(if memory { "helpLoad('mem')" } else { "helpLoad('cpu')" });
            Ok::<(), Error>(())
        })
        .show()
        .map_err(|e| e.to_string())
}
#[tauri::command(async)]
fn close_app(app: String) -> Res<bool> {
    may_change()?;
    memory::close(&app)
}
#[tauri::command(async)]
fn turn_off_encryption(drive: String) -> Res<()> {
    may_change()?;
    security::decrypt(&drive)
}
#[tauri::command(async)]
fn find_recovery_key(drive: String) -> Res<(bool, bool)> {
    may_change()?;
    security::recovery_key(&drive)
}
#[tauri::command(async)]
fn run_defender(step: String) -> Res<()> {
    may_change()?;
    security::defender(&step)
}
#[tauri::command(async)]
fn check_windows(fix: bool, iso: String) -> Res<repair::Health> {
    may_change()?;
    repair::windows_files(fix, &iso)
}
#[tauri::command(async)]
fn make_restore_point(enable: bool) -> Res<&'static str> {
    may_change()?;
    repair::restore_point(enable)
}
#[tauri::command(async)]
fn turn_on_search() -> Res<()> {
    may_change()?;
    search::turn_on()
}
#[tauri::command(async)]
fn held_apps() -> Res<Vec<control::Group>> {
    control::list()
}
/// Reads files that are already on the disk; writes nothing.
#[tauri::command(async)]
fn measure_disk(id: u32) -> Res<speed::Reading> {
    speed::measure(id)
}
#[tauri::command(async)]
fn hold_app(app: String, mode: String) -> Res<usize> {
    may_change()?;
    control::set(&app, &mode)
}
#[tauri::command(async)]
fn follow_held() -> Res<()> {
    may_change()?;
    control::follow()
}
#[tauri::command(async)]
fn switch_task(path: String, on: bool) -> Res<()> {
    may_change()?;
    tasks::set(&path, on)
}
#[tauri::command(async)]
fn pick_iso() -> Option<String> {
    who::pick("Windows ISO (*.iso)\0*.iso\0\0")
}
#[tauri::command(async)]
fn restart_explorer() -> Res<()> {
    may_change()?;
    procs::restart_explorer()
}
#[tauri::command(async)]
fn run_service(name: String, step: String) -> Res<()> {
    may_change()?;
    services::run(&name, &step)
}
#[tauri::command(async)]
fn get_facts(what: String) -> Res<serde_json::Value> {
    facts::get(&what)
}
#[tauri::command(async)]
fn end_process(targets: Vec<procs::Target>, admin: bool) -> Res<procs::Ended> {
    may_change()?;
    procs::end(&targets, admin)
}
#[tauri::command(async)]
fn list_drivers() -> Res<serde_json::Value> {
    drivers::installed()
}
#[tauri::command(async)]
fn check_drivers() -> Res<serde_json::Value> {
    drivers::offered()
}
#[tauri::command(async)]
fn open_page(page: String) -> Res<()> {
    win::open(&page)
}
#[tauri::command(async)]
fn list_history() -> Res<Vec<history::View>> {
    history::views()
}
#[tauri::command(async)]
fn undo_action(id: u64) -> Res<String> {
    may_change()?;
    tweaks::undo(id)
}
#[tauri::command(async)]
fn get_live() -> Res<procs::Live> {
    procs::live(22)
}
#[tauri::command(async)]
fn get_icon(app: String) -> Res<tauri::ipc::Response> {
    icon::of(&app).map(tauri::ipc::Response::new)
}
#[tauri::command(async)]
fn list_ports() -> Res<Vec<who::Port>> {
    who::ports()
}
#[tauri::command(async)]
fn file_holders(path: String) -> Res<Vec<who::Holder>> {
    who::holders(&path)
}
#[tauri::command(async)]
fn pick_file() -> Option<String> {
    who::pick("")
}

fn main() {
    if !win::is_windows_11() {
        win::message("Windows Optimizer needs Windows 11.");
        return;
    }
    // Left over only if the app or the PC stopped without warning.
    control::end_pauses();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![
            get_metrics, list_tweaks, apply_tweaks, reset_tweak, get_version, scan_junk, clean_junk, list_startup, set_startup,
            list_processes, end_process, list_drivers, check_drivers, open_page, get_facts, uninstall_app, user_step, add_user, remove_profile, backup_profile, pick_folder, install_drivers, search_catalog, open_tool, size_start, size_stop, size_state, size_view, size_biggest, size_show, get_memory, free_memory, warn_load, close_app, turn_off_encryption, find_recovery_key, run_defender, check_windows, make_restore_point, turn_on_search, held_apps, measure_disk, hold_app, follow_held, switch_task, pick_iso, restart_explorer, run_service, process_detail, list_history, undo_action,
            is_read_only, get_live, get_icon, list_ports, file_holders, pick_file
        ])
        .build(tauri::generate_context!())
        .expect("could not start the window")
        .run(|_, e| {
            if let tauri::RunEvent::Exit = e {
                control::end_pauses();
            }
        });
}
