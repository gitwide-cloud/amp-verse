//! Same native OS memory enforcement as the existing optional stem worker.
use crate::Result;
#[cfg(windows)]
fn err(error: impl std::fmt::Display) -> Box<dyn std::error::Error> {
    error.to_string().into()
}
#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    pub const KIND: &str = "linux-address-space-bytes";
    pub struct Limit;
    pub fn install(mib: usize) -> Result<Limit> {
        let mut old = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut old) } != 0 {
            return Err("Cannot inspect worker memory limit".into());
        }
        let cap = (mib as u64 * 1024 * 1024).min(old.rlim_max);
        let value = libc::rlimit {
            rlim_cur: cap,
            rlim_max: old.rlim_max,
        };
        if unsafe { libc::setrlimit(libc::RLIMIT_AS, &value) } != 0 {
            return Err("Cannot enforce worker memory limit".into());
        }
        Ok(Limit)
    }
    pub fn peak_rss() -> Result<u64> {
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
        if unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) } != 0 {
            return Err("Worker memory telemetry unavailable".into());
        }
        Ok(unsafe { usage.assume_init() }.ru_maxrss as u64 * 1024)
    }
}
#[cfg(windows)]
mod platform {
    use super::*;
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_JOB_MEMORY,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                SetInformationJobObject,
            },
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::GetCurrentProcess,
        },
    };
    pub const KIND: &str = "windows-job-commit-bytes";
    pub struct Limit(HANDLE);
    impl Drop for Limit {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
    pub fn install(mib: usize) -> Result<Limit> {
        let job = Limit(unsafe { CreateJobObjectW(None, None) }.map_err(err)?);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_JOB_MEMORY;
        info.JobMemoryLimit = mib * 1024 * 1024;
        unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                &info as *const _ as _,
                std::mem::size_of_val(&info) as u32,
            )
        }
        .map_err(err)?;
        unsafe { AssignProcessToJobObject(job.0, GetCurrentProcess()) }.map_err(err)?;
        Ok(job)
    }
    pub fn peak_rss() -> Result<u64> {
        let mut info = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut info,
                std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            )
        }
        .map_err(err)?;
        Ok(info.PeakWorkingSetSize as u64)
    }
}
#[cfg(not(any(target_os = "linux", windows)))]
mod platform {
    use super::*;
    pub const KIND: &str = "unsupported";
    pub fn install(_: usize) -> Result<()> {
        Err("Worker OS memory limits are not implemented on this platform".into())
    }
    pub fn peak_rss() -> Result<u64> {
        Err("Worker memory telemetry unavailable".into())
    }
}

pub use platform::{KIND, install, peak_rss};
