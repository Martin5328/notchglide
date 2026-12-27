//! NotchGlide
//!
//! Corrige el scroll de una rueda defectuosa: el primer tick de una rafaga fija
//! la direccion y todos los ticks siguientes (dentro de la ventana de tiempo)
//! se fuerzan a esa misma direccion, sin importar lo que reporte el mouse.
//!
#![windows_subsystem = "windows"]

const DEFAULT_CONFIG: &str = include_str!("config.txt");
const STATS_EVENT: &str = "Local\\NotchGlideStats";
const HOTKEY_ID: i32 = 1;
const CHECK_MS: u64 = 60_000;

mod filter;
use filter::{Config, Filter};
use std::cell::{Cell, RefCell};
use std::sync::mpsc::{self, SyncSender};

use std::fs::File;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HANDLE, LPARAM,
    LRESULT, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, SendInput, UnregisterHotKey, INPUT, INPUT_0, INPUT_MOUSE, MOD_ALT, MOD_CONTROL,
    MOD_NOREPEAT, MOUSEEVENTF_WHEEL, MOUSEINPUT, VK_F10,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, MsgWaitForMultipleObjects, PeekMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, HC_ACTION, HHOOK, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, PM_REMOVE,
    QS_ALLINPUT, WH_MOUSE_LL, WM_HOTKEY, WM_MOUSEWHEEL, WM_QUIT,
};

// Derechos de acceso (valores estables de Win32).
const SYNCHRONIZE: u32 = 0x0010_0000;
const EVENT_MODIFY_STATE: u32 = 0x0002;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MUTEX_NAME: &str = "Local\\NotchGlideMutex";
const TOGGLE_EVENT: &str = "Local\\NotchGlideToggle";
const EXIT_EVENT: &str = "Local\\NotchGlideExit";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "NotchGlide";

// Marca de los eventos inyectados por nosotros. Debe caber en 32 bits: Windows
// conserva solo la parte baja de dwExtraInfo al entregar el evento al hook.
const MAGIC: usize = 0x5346_5801;

fn data_dir() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(v) if !v.is_empty() => PathBuf::from(v).join("NotchGlide"),
        _ => std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from(".")),
    }
}

fn installed_exe() -> PathBuf {
    data_dir().join("NotchGlide.exe")
}

fn config_path() -> PathBuf {
    data_dir().join("config.txt")
}

fn log_path() -> PathBuf {
    data_dir().join("scroll.log")
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn inject_wheel(delta: i32) -> Result<(), u32> {
    let inputs = [INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: delta as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }];
    unsafe {
        SetLastError(0);
        let sent = SendInput(1, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        let err = GetLastError();

        if sent == 1 {
            Ok(())
        } else {
            Err(err)
        }
    }
}

unsafe fn create_single_instance() -> Option<HANDLE> {
    let name = wide(MUTEX_NAME);
    SetLastError(0);
    // bInitialOwner = 1: mientras el proceso viva, el mutex no esta senalizado;
    // al terminar, queda "abandoned" y quien espere despierta.
    let h = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
    if h.is_null() {
        return None;
    }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        CloseHandle(h);
        return None;
    }
    Some(h)
}

#[derive(Clone, Copy, Default)]
struct Stats {
    ticks: u64,
    requested: u64,
    bypassed: u64,
    renewals: u64,
    renewal_errors: u64,
    hotkey_active: bool,
    hook_installed: bool,
}

enum Job {
    Inject(i32),
    Log(u64, i32, i32),
    Report(Stats, Config, bool),
}

// WH_MOUSE_LL se ejecuta en el hilo que lo instaló. El inyector no toca el filtro.
thread_local! {
    static CONFIG: Cell<Config> = Cell::new(Config::default());
    static FILTER: Cell<Filter> = Cell::new(Filter::default());
    static PAUSED: Cell<bool> = const { Cell::new(false) };
    static SEEN: Cell<bool> = const { Cell::new(false) };
    static STATS: Cell<Stats> = Cell::new(Stats::default());
    static WORKER: RefCell<Option<SyncSender<Job>>> = const { RefCell::new(None) };
}

fn queue(job: Job) -> bool {
    WORKER.with_borrow(|tx| tx.as_ref().is_some_and(|tx| tx.try_send(job).is_ok()))
}

fn toggle_pause() {
    PAUSED.set(!PAUSED.get());
    FILTER.set(Filter::default());
}

fn worker(rx: mpsc::Receiver<Job>, debug: bool) {
    let mut log = if debug {
        File::create(log_path()).ok()
    } else {
        None
    };
    let (mut sent, mut errors, mut last_error) = (0u64, 0u64, 0u32);
    while let Ok(job) = rx.recv() {
        match job {
            Job::Inject(delta) => match inject_wheel(delta) {
                Ok(()) => sent += 1,
                Err(e) => {
                    errors += 1;
                    last_error = e;
                }
            },
            Job::Log(t, raw, out) => {
                if let Some(f) = &mut log {
                    let _ = writeln!(f, "[{t}] raw={raw:+} output={out:+}");
                }
            }
            Job::Report(stats, cfg, paused) => {
                let report = format!(
                    "version={}\npid={}\npaused={paused}\ntimeout_ms={}\nmode={}\nsmart_reverse={}\nreverse_threshold={}\nfirst_guard={}\nhook_installed={}\nhotkey_active={}\nauto_recover={}\ndebug={}\nticks={}\ncorrections_requested={}\nsent={sent}\nsend_errors={errors}\nlast_send_error={last_error}\nbypassed={}\nrenewals={}\nrenewal_errors={}\n",
                    env!("CARGO_PKG_VERSION"),std::process::id(), cfg.timeout_ms, if cfg.mode_idle {"idle"} else {"first"},
                    cfg.smart_reverse,cfg.reverse_threshold,cfg.first_guard,stats.hook_installed,stats.hotkey_active,cfg.auto_recover,cfg.debug,
                    stats.ticks,stats.requested,stats.bypassed,stats.renewals,stats.renewal_errors);
                let _ = std::fs::write(data_dir().join("stats.txt"), report);
            }
        }
    }
}

fn handle_tick(now: u64, raw: i32) -> bool {
    if raw == 0 || PAUSED.get() {
        return false;
    }
    let cfg = CONFIG.get();
    let mut filter = FILTER.get();
    let out = filter.tick(now, raw, &cfg);
    FILTER.set(filter);
    let mut stats = STATS.get();
    stats.ticks += 1;
    let mut block = false;
    if out != raw {
        // Solo se descarta el original si se pudo poner la corrección en la cola.
        block = queue(Job::Inject(out));
        if block {
            stats.requested += 1;
        } else {
            stats.bypassed += 1;
        }
    }
    STATS.set(stats);
    if cfg.debug {
        queue(Job::Log(now, raw, if block { out } else { raw }));
    }
    block
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        SEEN.set(true);
        if wparam == WM_MOUSEWHEEL as usize {
            let info = &*(lparam as *const MSLLHOOKSTRUCT);
            if info.dwExtraInfo != MAGIC {
                let raw = (info.mouseData >> 16) as i16 as i32;
                if handle_tick(GetTickCount64(), raw) {
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

unsafe fn install_hook() -> HHOOK {
    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), std::ptr::null_mut(), 0)
}

// Si Windows retira el hook silenciosamente, deja de llegar incluso WM_MOUSEMOVE.
// Se renueva también tras inactividad real. Nunca se reinicia el filtro por esto.
unsafe fn check_hook(hook: &mut HHOOK) {
    if SEEN.replace(false) && !hook.is_null() {
        return;
    }
    let mut stats = STATS.get();
    let replacement = install_hook();
    if replacement.is_null() {
        stats.renewal_errors += 1;
    } else {
        if !hook.is_null() {
            UnhookWindowsHookEx(*hook);
        }
        *hook = replacement;
        stats.hook_installed = true;
        stats.renewals += 1;
    }
    STATS.set(stats);
}

fn run(debug_flag: bool) {
    let mut cfg = Config::parse(&std::fs::read_to_string(config_path()).unwrap_or_default());
    cfg.debug |= debug_flag;
    CONFIG.set(cfg);
    unsafe {
        let Some(mutex) = create_single_instance() else {
            return;
        };
        let mut msg: MSG = std::mem::zeroed();
        PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        let handles = [TOGGLE_EVENT, EXIT_EVENT, STATS_EVENT]
            .map(|name| CreateEventW(std::ptr::null(), 0, 0, wide(name).as_ptr()));
        if handles.iter().all(|h| !h.is_null()) {
            run_loop(&handles, &mut msg, cfg);
        }
        for h in handles {
            if !h.is_null() {
                CloseHandle(h);
            }
        }
        CloseHandle(mutex);
    }
}

unsafe fn run_loop(handles: &[HANDLE; 3], msg: &mut MSG, cfg: Config) {
    let (tx, rx) = mpsc::sync_channel(256);
    let Ok(thread) = std::thread::Builder::new()
        .name("injector".into())
        .stack_size(128 * 1024)
        .spawn(move || worker(rx, cfg.debug))
    else {
        return;
    };
    WORKER.replace(Some(tx));
    let mut hook = install_hook();
    if hook.is_null() && !cfg.auto_recover {
        WORKER.take();
        let _ = thread.join();
        return;
    }
    let hotkey_active = cfg.hotkey
        && RegisterHotKey(
            std::ptr::null_mut(),
            HOTKEY_ID,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_F10 as u32,
        ) != 0;
    STATS.set(Stats {
        hotkey_active,
        hook_installed: !hook.is_null(),
        renewal_errors: u64::from(hook.is_null()),
        ..Stats::default()
    });
    let mut next = GetTickCount64() + if hook.is_null() { 3000 } else { CHECK_MS };
    'outer: loop {
        let wait = if cfg.auto_recover {
            next.saturating_sub(GetTickCount64()).min(CHECK_MS) as u32
        } else {
            u32::MAX
        };
        let r = MsgWaitForMultipleObjects(3, handles.as_ptr(), 0, wait, QS_ALLINPUT);
        if r == WAIT_OBJECT_0 {
            toggle_pause();
        } else if r == WAIT_OBJECT_0 + 1 {
            break;
        } else if r == WAIT_OBJECT_0 + 2 {
            queue(Job::Report(STATS.get(), cfg, PAUSED.get()));
        } else if r == WAIT_OBJECT_0 + 3 {
            while PeekMessageW(msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                if msg.message == WM_HOTKEY && msg.wParam == HOTKEY_ID as usize && hotkey_active {
                    toggle_pause();
                }
            }
        } else if r != WAIT_TIMEOUT {
            break;
        }
        if cfg.auto_recover && GetTickCount64() >= next {
            check_hook(&mut hook);
            next = GetTickCount64() + if hook.is_null() { 3000 } else { CHECK_MS };
        }
    }
    if hotkey_active {
        UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID);
    }
    if !hook.is_null() {
        UnhookWindowsHookEx(hook);
    }
    WORKER.take();
    let _ = thread.join();
}

fn same_file(a: &Path, b: &Path) -> bool {
    let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
    ca.to_string_lossy()
        .eq_ignore_ascii_case(&cb.to_string_lossy())
}

/// Pide a la instancia en ejecucion que termine y espera a que lo haga.
fn stop_running_instance() {
    unsafe {
        let exit_name = wide(EXIT_EVENT);
        let ev = OpenEventW(EVENT_MODIFY_STATE, 0, exit_name.as_ptr());
        if !ev.is_null() {
            SetEvent(ev);
            CloseHandle(ev);
        }
        let mutex_name = wide(MUTEX_NAME);
        let m = OpenMutexW(SYNCHRONIZE, 0, mutex_name.as_ptr());
        if !m.is_null() {
            WaitForSingleObject(m, 3000);
            CloseHandle(m);
        }
    }
}

fn register_autostart(exe: &Path) {
    let subkey = wide(RUN_KEY);
    let value_name = wide(RUN_VALUE);
    let value = wide(&format!("\"{}\"", exe.display()));
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        ) == ERROR_SUCCESS
        {
            RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr() as *const u8,
                (value.len() * std::mem::size_of::<u16>()) as u32,
            );
            RegCloseKey(hkey);
        }
    }
}

fn unregister_autostart() {
    let subkey = wide(RUN_KEY);
    let value_name = wide(RUN_VALUE);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        ) == ERROR_SUCCESS
        {
            RegDeleteValueW(hkey, value_name.as_ptr());
            RegCloseKey(hkey);
        }
    }
}

fn install() {
    let dir = data_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }

    let target = installed_exe();
    let current = std::env::current_exe().unwrap_or_default();

    // Detiene la instancia previa (si existe) para poder reemplazar el exe.
    stop_running_instance();

    if !same_file(&current, &target) {
        let mut ok = false;
        for _ in 0..20 {
            if std::fs::copy(&current, &target).is_ok() {
                ok = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if !ok {
            return;
        }
    }

    if !config_path().exists() {
        let _ = std::fs::write(config_path(), DEFAULT_CONFIG);
    }

    register_autostart(&target);

    // Arranca la copia instalada ahora mismo (el autoarranque la lanzara en cada inicio de sesion).
    let _ = Command::new(&target)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

fn uninstall() {
    unregister_autostart();
    stop_running_instance();

    let dir = data_dir();
    let target = installed_exe();
    let current = std::env::current_exe().unwrap_or_default();

    let _ = std::fs::remove_file(config_path());
    let _ = std::fs::remove_file(log_path());
    let _ = std::fs::remove_file(dir.join("stats.txt"));

    if same_file(&current, &target) {
        // No se puede borrar el exe mientras se ejecuta: se programa el borrado
        // con cmd tras una breve espera (sin ventana).
        let cmd = format!(
            "ping -n 2 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\"",
            target.display(),
            dir.display()
        );
        let _ = Command::new("cmd.exe")
            .arg("/C")
            .raw_arg(cmd)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    } else {
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::remove_dir(&dir);
    }
}

fn signal(event: &str) {
    let name = wide(event);
    unsafe {
        let ev = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if !ev.is_null() {
            SetEvent(ev);
            CloseHandle(ev);
        }
    }
}

// Do not run two filters on the same physical wheel after a rename.
fn legacy_active() -> bool {
    unsafe {
        let handle = OpenMutexW(SYNCHRONIZE, 0, wide("Local\\MouseScrollFixMutex").as_ptr());
        if handle.is_null() {
            return false;
        }
        CloseHandle(handle);
        true
    }
}

fn main() {
    let mut do_install = false;
    let mut do_uninstall = false;
    let mut do_quit = false;
    let mut do_toggle = false;
    let mut stats = false;
    let mut debug_flag = false;

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--quit" => do_quit = true,
            "--install" => do_install = true,
            "--uninstall" => do_uninstall = true,
            "--stats" => stats = true,
            "--toggle" => do_toggle = true,
            "--debug" => debug_flag = true,
            _ => {}
        }
    }

    if !do_uninstall && !do_quit && !do_toggle && !stats && legacy_active() {
        if do_install {
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    MessageBoxW, MB_ICONINFORMATION,
                };
                MessageBoxW(std::ptr::null_mut(),
                    wide("Another wheel filter is running. Close the previous version before installing NotchGlide.").as_ptr(),
                    wide("NotchGlide").as_ptr(),MB_ICONINFORMATION);
            }
        }
        std::process::exit(2);
    }
    if do_uninstall {
        uninstall();
    } else if do_install {
        install();
    } else if do_quit {
        signal(EXIT_EVENT);
    } else if do_toggle {
        signal(TOGGLE_EVENT);
    } else if stats {
        signal(STATS_EVENT);
    } else {
        run(debug_flag);
    }
}

#[cfg(test)]
mod integration {
    use super::*;

    #[test]
    fn pause_bypasses_and_resume_resets() {
        let (tx, rx) = mpsc::sync_channel(4);
        WORKER.replace(Some(tx));
        assert!(!handle_tick(0, -120));
        assert!(handle_tick(5, 30));
        assert!(matches!(rx.try_recv(), Ok(Job::Inject(-30))));
        toggle_pause();
        assert!(!handle_tick(7, 30));
        toggle_pause();
        assert!(!handle_tick(9, 120));
        assert!(handle_tick(10, -60));
        assert!(matches!(rx.try_recv(), Ok(Job::Inject(60))));
        assert_eq!(STATS.get().ticks, 4);
        assert_eq!(STATS.get().requested, 2);
        assert!(rx.try_recv().is_err());
        WORKER.take();
    }

    #[test]
    fn queue_failure_never_swallows_original() {
        let (tx, rx) = mpsc::sync_channel(1);
        WORKER.replace(Some(tx));
        assert!(!handle_tick(0, 120));
        assert!(handle_tick(1, -120));
        assert!(!handle_tick(2, -120));
        drop(rx);
        assert!(!handle_tick(3, -120));
        assert_eq!(STATS.get().bypassed, 2);
        WORKER.take();
    }

    #[test]
    fn windows_vertical_wheel_preserves_magnitude() {
        let (tx, rx) = mpsc::sync_channel(4);
        WORKER.replace(Some(tx));
        let mut input: MSLLHOOKSTRUCT = unsafe { std::mem::zeroed() };
        input.mouseData = (-90i32 as u32) << 16;
        assert!(!handle_tick(unsafe { GetTickCount64() }, 120));
        let result = unsafe {
            mouse_hook(
                HC_ACTION as i32,
                WM_MOUSEWHEEL as usize,
                &input as *const _ as LPARAM,
            )
        };
        assert_eq!(result, 1);
        assert!(matches!(rx.try_recv(), Ok(Job::Inject(90))));
        WORKER.take();
    }
}
