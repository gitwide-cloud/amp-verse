//! One process-lifetime passive OS network subscription. No timer or network requests.
use std::sync::{Arc, OnceLock};
type Callback = Arc<dyn Fn() + Send + Sync>;
static CALLBACK: OnceLock<Callback> = OnceLock::new();
static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
#[cfg(any(windows, target_os = "linux"))]
fn changed() {
    if let Some(callback) = CALLBACK.get() {
        callback()
    }
}
pub fn subscribe(callback: Callback) -> Result<(), String> {
    STARTED
        .get_or_init(|| {
            CALLBACK
                .set(callback)
                .map_err(|_| "Network listener already registered")?;
            platform()
        })
        .clone()
}
#[cfg(windows)]
fn platform() -> Result<(), String> {
    use std::ffi::c_void;
    #[link(name = "iphlpapi")]
    unsafe extern "system" {
        fn NotifyIpInterfaceChange(
            family: u16,
            callback: unsafe extern "system" fn(*mut c_void, *mut c_void, i32),
            context: *mut c_void,
            initial: u8,
            handle: *mut *mut c_void,
        ) -> u32;
    }
    unsafe extern "system" fn notification(_context: *mut c_void, _row: *mut c_void, _kind: i32) {
        changed()
    }
    let mut handle = std::ptr::null_mut();
    // The callback and registration are retained for this process lifetime. No borrowed context.
    // https://learn.microsoft.com/windows/win32/api/netioapi/nf-netioapi-notifyipinterfacechange
    let result =
        unsafe { NotifyIpInterfaceChange(0, notification, std::ptr::null_mut(), 0, &mut handle) };
    if result != 0 {
        return Err(format!(
            "Network change subscription unavailable ({result}); use Refresh"
        ));
    }
    Ok(())
}
#[cfg(target_os = "linux")]
fn platform() -> Result<(), String> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // Passive route multicast membership as specified by netlink(7); never sends a message.
    // https://man7.org/linux/man-pages/man7/netlink.7.html
    let raw = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_ROUTE,
        )
    };
    if raw < 0 {
        return Err("Network change subscription unavailable; use Refresh".into());
    }
    let socket = unsafe { OwnedFd::from_raw_fd(raw) };
    let mut address: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    address.nl_family = libc::AF_NETLINK as u16;
    address.nl_groups =
        (libc::RTMGRP_LINK | libc::RTMGRP_IPV4_IFADDR | libc::RTMGRP_IPV6_IFADDR) as u32;
    let bound = unsafe {
        libc::bind(
            socket.as_raw_fd(),
            (&address as *const libc::sockaddr_nl).cast(),
            std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        )
    };
    if bound != 0 {
        return Err("Network change subscription unavailable; use Refresh".into());
    }
    std::thread::Builder::new()
        .name("amp-network-events".into())
        .spawn(move || {
            let mut buffer = [0u8; 8192];
            loop {
                let count = unsafe {
                    libc::recv(
                        socket.as_raw_fd(),
                        buffer.as_mut_ptr().cast(),
                        buffer.len(),
                        0,
                    )
                };
                if count > 0 {
                    changed()
                } else if count == 0
                    || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
                {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(not(any(windows, target_os = "linux")))]
fn platform() -> Result<(), String> {
    Err("Automatic network reconnection is unavailable on this platform; use Refresh".into())
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    #[test]
    fn registers_native_listener_and_delivers_an_event_without_a_timer() {
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let received = count.clone();
        subscribe(Arc::new(move || {
            received.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }))
        .expect("native network subscription");
        let before = count.load(std::sync::atomic::Ordering::SeqCst);
        changed();
        assert!(count.load(std::sync::atomic::Ordering::SeqCst) > before);
    }
}
