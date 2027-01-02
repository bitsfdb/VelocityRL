/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
#![windows_subsystem = "windows"]

fn main() {
  let args: Vec<String> = std::env::args().collect();

  if args.iter().any(|a| a == "--help" || a == "-h" || a == "help") {
    print_help();
    return;
  }

  if args.iter().any(|a| a == "--kill" || a == "-k" || a == "--exit" || a == "--quit") {
    #[cfg(windows)]
    {
      app_lib::psynet::kill_proxy_on_exit();
      let _ = std::process::Command::new("taskkill").args(["/F", "/IM", "velocity-rl.exe"]).status();
      return;
    }
    // Linux: a running instance is asked to quit through the single-instance
    // channel (it cleans up after itself); with none running there is nothing to do.
    #[cfg(target_os = "linux")]
    if !other_instance_running() {
      println!("VelocityRL is not running.");
      return;
    }
  }

  // The privileged helper the app starts for itself (see linux_sys.rs).
  #[cfg(target_os = "linux")]
  if args.iter().any(|a| a == app_lib::linux_sys::HELPER_FLAG) {
    std::process::exit(app_lib::linux_sys::helper_main(&args));
  }

  #[cfg(windows)]
  if let Some(pid) = args.iter().position(|a| a == "--watchdog-launch").and_then(|i| args.get(i + 1)) {
    app_lib::jobobject::launch_watchdog(pid);
    return;
  }

  if let Some(idx) = args.iter().position(|a| a == "--watchdog") {
    if let Some(pid_str) = args.get(idx + 1) {
      if let Ok(pid) = pid_str.parse::<u32>() {
        run_watchdog(pid);
        return;
      }
    }
  }

  let is_recover = args.iter().any(|a| {
    a == "--recover"
      || a == "recover"
      || a == "--restore"
      || a == "restore"
      || a == "--revert"
      || a == "revert"
      || a == "--clean"
      || a == "clean"
      || a == "--cleanup"
      || a == "cleanup"
      || a == "--reset"
      || a == "reset"
      || a == "--uninstall"
      || a == "uninstall"
  });

  #[cfg(target_os = "linux")]
  {
    let is_root = unsafe { libc::geteuid() == 0 };
    let wants_setup = args.iter().any(|a| a == "--setup" || a == "setup");

    if is_recover || wants_setup {
      let flag = if is_recover { "--recover" } else { "--setup" };
      if !is_root {
        // One authorization prompt; everything else runs as root in the copy of this program.
        let exe = std::env::var_os("APPIMAGE")
          .map(std::path::PathBuf::from)
          .filter(|p| p.is_file())
          .or_else(|| std::env::current_exe().ok())
          .unwrap_or_else(|| std::path::PathBuf::from("./velocity-rl"));
        let status = std::process::Command::new("pkexec").arg(&exe).arg(flag).status();
        match status {
          Ok(s) if s.success() => return,
          Ok(s) => std::process::exit(s.code().unwrap_or(1)),
          Err(_) => {
            eprintln!("[-] pkexec (polkit) is not available. Run this instead:");
            eprintln!("    sudo {} {flag}", exe.display());
            std::process::exit(1);
          }
        }
      }
      std::process::exit(if is_recover {
        app_lib::linux_sys::cli_recover()
      } else {
        app_lib::linux_sys::cli_setup()
      });
    }

    if is_root {
      // Started with sudo: do the privileged work while still root, keep a
      // root helper for cleaning up at exit, then run the window as the user.
      prepare_environment_for_user();
      if app_lib::linux_sys::request_ports().is_err() || app_lib::linux_sys::request_ca().is_err() {
        eprintln!("[-] Could not prepare the system; VelocityRL will ask again when it needs to.");
      }
      if let Err(e) = drop_privileges_to_user() {
        eprintln!("[-] {e}");
        std::process::exit(1);
      }
    }
    configure_webview_environment(is_root);
  }

  #[cfg(windows)]
  {
    if is_recover {
      run_cli_recover_windows();
      return;
    }
  }

  app_lib::run();
}

fn print_help() {
  println!("==========================================");
  println!("  VelocityRL v{}", env!("CARGO_PKG_VERSION"));
  println!("==========================================");
  println!();
  println!("Usage: velocity-rl [OPTIONS]");
  println!();
  println!("Options:");
  println!("  --setup       (Linux) Allow ports 80/443 and trust the VelocityRL certificate permanently");
  println!("  --recover     Undo every system change so Rocket League works independently");
  println!("  --help, -h    Show this help message");
  println!();
  #[cfg(target_os = "linux")]
  println!("Note: VelocityRL asks for administrator rights once per session (polkit) to redirect");
  #[cfg(target_os = "linux")]
  println!("      Rocket League to its local proxy, and undoes that when it closes.");
  println!();
}

/// True when another VelocityRL window process (not a helper or watchdog) is running.
#[cfg(target_os = "linux")]
fn other_instance_running() -> bool {
  let Ok(me) = std::env::current_exe() else { return false };
  let me_name = me.file_name().map(|n| n.to_os_string());
  let my_pid = std::process::id();
  let Ok(entries) = std::fs::read_dir("/proc") else { return false };
  for e in entries.flatten() {
    let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
    if pid == my_pid {
      continue;
    }
    let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) else { continue };
    // "(deleted)" is appended when the file was replaced by an update.
    let exe_name = exe.file_name().map(|n| n.to_string_lossy().trim_end_matches(" (deleted)").to_string());
    if exe_name.as_deref() != me_name.as_deref().and_then(|n| n.to_str()) {
      continue;
    }
    let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let cmd = String::from_utf8_lossy(&cmd);
    if cmd.contains("--root-helper") || cmd.contains("--watchdog") {
      continue;
    }
    return true;
  }
  false
}

/// WebKitGTK settings. The renderer workaround is for GPU drivers that show a
/// blank window; the sandbox is only switched off when running as root (it
/// cannot start there), never for a normal user session.
#[cfg(target_os = "linux")]
fn configure_webview_environment(still_root: bool) {
  if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
    std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
  }
  if still_root && std::env::var_os("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS").is_none() {
    std::env::set_var("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1");
  }
  if std::env::var_os("GDK_BACKEND").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_some() {
    std::env::set_var("GDK_BACKEND", "wayland,x11");
  }
}

/// A process that was started through sudo has root's environment; give it
/// the desktop user's session variables so the window opens on their screen.
#[cfg(target_os = "linux")]
fn prepare_environment_for_user() {
  use std::os::unix::fs::MetadataExt;
  let Some(user) = app_lib::linux_env::desktop_user() else {
    eprintln!("[-] Could not tell which user to open the window for. Start VelocityRL without sudo.");
    return;
  };

  let runtime = std::path::PathBuf::from(format!("/run/user/{}", user.uid));
  if runtime.is_dir() {
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
      if let Ok(entries) = std::fs::read_dir(&runtime) {
        let mut sockets: Vec<String> = entries
          .flatten()
          .map(|e| e.file_name().to_string_lossy().into_owned())
          .filter(|n| n.starts_with("wayland-") && !n.ends_with(".lock"))
          .collect();
        sockets.sort();
        if let Some(first) = sockets.first() {
          std::env::set_var("WAYLAND_DISPLAY", first);
        }
      }
    }
    let bus = runtime.join("bus");
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() && bus.exists() {
      std::env::set_var("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}", bus.display()));
    }
  }

  // Display variables from the user's own processes (never someone else's).
  if std::env::var_os("DISPLAY").is_none() || std::env::var_os("WAYLAND_DISPLAY").is_none() {
    if let Ok(entries) = std::fs::read_dir("/proc") {
      for e in entries.flatten() {
        if !e.file_name().to_string_lossy().chars().all(|c| c.is_ascii_digit()) {
          continue;
        }
        if std::fs::metadata(e.path()).map(|m| m.uid()).ok() != Some(user.uid) {
          continue;
        }
        let Ok(raw) = std::fs::read(e.path().join("environ")) else { continue };
        for chunk in raw.split(|&b| b == 0) {
          let Ok(line) = std::str::from_utf8(chunk) else { continue };
          for key in ["WAYLAND_DISPLAY", "DISPLAY", "XAUTHORITY"] {
            if let Some(val) = line.strip_prefix(&format!("{key}=")) {
              if !val.is_empty() && std::env::var_os(key).is_none() {
                std::env::set_var(key, val);
              }
            }
          }
        }
        if std::env::var_os("DISPLAY").is_some() && std::env::var_os("WAYLAND_DISPLAY").is_some() {
          break;
        }
      }
    }
  }
  if std::env::var_os("DISPLAY").is_none() {
    for (sock, display) in [("/tmp/.X11-unix/X0", ":0"), ("/tmp/.X11-unix/X1", ":1")] {
      if std::path::Path::new(sock).exists() {
        std::env::set_var("DISPLAY", display);
        break;
      }
    }
  }
  if std::env::var_os("XAUTHORITY").is_none() {
    for cand in [user.home.join(".Xauthority"), runtime.join("Xauthority")] {
      if cand.exists() {
        std::env::set_var("XAUTHORITY", cand);
        break;
      }
    }
  }
  std::env::set_var("HOME", &user.home);
  std::env::set_var("USER", &user.name);
  std::env::set_var("LOGNAME", &user.name);
  std::env::remove_var("XDG_CONFIG_HOME");
  std::env::remove_var("XDG_DATA_HOME");
  std::env::remove_var("XDG_CACHE_HOME");
}

/// Become the desktop user for good. Fails loudly: carrying on as root with a
/// window open would be worse than not starting.
#[cfg(target_os = "linux")]
fn drop_privileges_to_user() -> Result<(), String> {
  if unsafe { libc::geteuid() } != 0 {
    return Ok(());
  }
  let user = app_lib::linux_env::desktop_user()
    .ok_or("Cannot tell which user to run as. Start VelocityRL as your normal user (it asks for administrator rights itself).")?;
  if user.uid == 0 {
    return Err("Refusing to open the window as root.".into());
  }
  println!("[*] Dropping to user '{}' (uid {})...", user.name, user.uid);
  let c_name = std::ffi::CString::new(user.name.clone()).map_err(|_| "invalid user name".to_string())?;
  unsafe {
    if libc::initgroups(c_name.as_ptr(), user.gid as _) != 0 {
      return Err("initgroups failed".into());
    }
    if libc::setgid(user.gid) != 0 || libc::setuid(user.uid) != 0 {
      return Err("could not drop root privileges".into());
    }
    // Make sure it cannot be undone.
    if libc::setuid(0) == 0 {
      return Err("root privileges could not be dropped for good".into());
    }
  }
  Ok(())
}

#[cfg(windows)]
fn run_cli_recover_windows() {
  println!("==========================================");
  println!("  VelocityRL System Recovery");
  println!("==========================================");
  println!("[*] Reverting hosts file...");
  let _ = app_lib::psynet::revert_config_hosts();
  println!("[*] Disabling system proxy...");
  app_lib::psynet::set_system_proxy_enabled(false);
  println!("[*] Flushing DNS cache...");
  let _ = std::process::Command::new("ipconfig").arg("/flushdns").status();
  println!("==========================================");
  println!("  [SUCCESS] System restored to normal!");
  println!("==========================================");
}

#[cfg(windows)]
fn run_watchdog(target_pid: u32) {
  const SYNCHRONIZE_ACCESS: u32 = 0x00100000;
  use windows_sys::Win32::Foundation::CloseHandle;
  use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE};

  unsafe {
    let handle = OpenProcess(SYNCHRONIZE_ACCESS, 0, target_pid);
    if !handle.is_null() {
      WaitForSingleObject(handle, INFINITE);
      CloseHandle(handle);
    }
  }

  // Parent process terminated (graceful, crash, or forceful termination).
  // A newly opened VelocityRL owns the proxy and hosts lines now: leave them.
  if app_lib::jobobject::app_running() {
    return;
  }
  app_lib::vanilla::disable_after_app_exit();
  let _ = app_lib::psynet::revert_config_hosts();
  app_lib::psynet::set_system_proxy_enabled(false);
  let _ = std::process::Command::new("ipconfig").arg("/flushdns").status();
}

#[cfg(not(windows))]
fn run_watchdog(target_pid: u32) {
  loop {
    std::thread::sleep(std::time::Duration::from_millis(500));
    if unsafe { libc::kill(target_pid as libc::pid_t, 0) } != 0 {
      break;
    }
  }
  app_lib::vanilla::disable_after_app_exit();
  let _ = app_lib::psynet::revert_config_hosts();
  app_lib::psynet::set_system_proxy_enabled(false);
}
