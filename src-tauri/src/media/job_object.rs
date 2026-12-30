//! Windows Job Object guard ensuring all child `ffmpeg.exe` / `ffprobe.exe` processes are
//! automatically terminated by the OS kernel if MinPlayer exits (including Tray Quit) or crashes.

use std::process::{Command, Output};

#[cfg(target_os = "windows")]
mod imp {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };

    struct JobHandle(isize);

    fn global_job() -> Option<HANDLE> {
        static JOB: OnceLock<Option<JobHandle>> = OnceLock::new();
        JOB.get_or_init(|| unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(job);
                return None;
            }
            Some(JobHandle(job as isize))
        })
        .as_ref()
        .map(|h| h.0 as HANDLE)
    }

    pub fn assign_pid_to_job(pid: u32) {
        let Some(job) = global_job() else {
            return;
        };
        unsafe {
            let proc_handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if !proc_handle.is_null() {
                let _ = AssignProcessToJobObject(job, proc_handle);
                CloseHandle(proc_handle);
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn assign_pid_to_job(_pid: u32) {}
}

pub use imp::assign_pid_to_job;

/// Spawn a blocking child command, immediately assign it to the Windows Job Object, and wait for output.
pub fn run_command_in_job(cmd: &mut Command) -> std::io::Result<Output> {
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let child = cmd.spawn()?;
    assign_pid_to_job(child.id());
    child.wait_with_output()
}
