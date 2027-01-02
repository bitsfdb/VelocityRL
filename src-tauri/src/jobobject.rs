/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
#[cfg(windows)]
static JOB: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Lets children outlive the app. The updater's installer is one: without this
/// it is killed as soon as VelocityRL closes to make way for it.
pub fn release() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::JobObjects::{
            JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        };
        let job = JOB.load(std::sync::atomic::Ordering::Relaxed);
        if job == 0 {
            return;
        }
        let limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        if SetInformationJobObject(job as _, JobObjectExtendedLimitInformation, &limits as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&limits) as u32) == 0 {
            crate::applog::event("jobobject: could not release child processes");
        }
    }
}

#[cfg(windows)]
pub fn init_job_object() {
    use std::mem;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            crate::applog::event("jobobject: CreateJobObjectW failed — proxy cleanup falls back to taskkill");
            return;
        }

        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        let ret = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &limits as *const _ as *const core::ffi::c_void,
            mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ret == 0 {
            crate::applog::event("jobobject: SetInformationJobObject failed");
            return;
        }

        if AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
            crate::applog::event("jobobject: AssignProcessToJobObject failed — proxy cleanup falls back to taskkill");
            return;
        }

        JOB.store(job as usize, std::sync::atomic::Ordering::Relaxed);
        crate::applog::event("jobobject: kill-on-close job active — all child processes die with VelocityRL");
    }
}

#[cfg(not(windows))]
pub fn init_job_object() {}

#[cfg(windows)]
const RUNNING: &str = "Local\\VelocityRL-running";

#[cfg(windows)]
fn running_name() -> Vec<u16> {
    RUNNING.encode_utf16().chain([0]).collect()
}

/// Held for as long as the app lives; Windows drops it however the app ends.
#[cfg(windows)]
pub fn mark_running() {
    let name = running_name();
    // SAFETY: the name is NUL-terminated. The handle is kept open on purpose.
    unsafe { windows_sys::Win32::System::Threading::CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
}

#[cfg(windows)]
pub fn app_running() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let name = running_name();
    // SAFETY: the name is NUL-terminated, and an opened handle is closed at once.
    unsafe {
        let handle = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        if handle.is_null() {
            return false;
        }
        CloseHandle(handle);
        true
    }
}

/// Start the cleanup helper outside the job, through a middle process that exits,
/// so neither closing the job nor ending the app's process tree takes it down.
#[cfg(windows)]
pub fn start_watchdog(exe: &std::path::Path, pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x01000000;
    let pid = pid.to_string();
    let spawn = |flags| std::process::Command::new(exe).args(["--watchdog-launch", &pid]).creation_flags(flags).spawn();
    if let Err(e) = spawn(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB) {
        crate::applog::event(&format!("watchdog: could not leave the job ({e}); a force close may skip cleanup"));
        let _ = spawn(CREATE_NO_WINDOW);
    }
}

/// The middle process: start the helper and exit.
#[cfg(windows)]
pub fn launch_watchdog(pid: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args(["--watchdog", pid]).creation_flags(CREATE_NO_WINDOW).spawn();
    }
}
