//! Whose pipe this is. The only place in murmur with calls that the compiler
//! cannot check, since no maintained library offers this.
#![expect(unsafe_code, reason = "Windows tells the owner only through its C API")]

use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null_mut,
};

use windows_sys::Win32::{
    Foundation::{ERROR_SUCCESS, LocalFree},
    Security::{
        Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT},
        EqualSid, GetTokenInformation, IsWellKnownSid, OWNER_SECURITY_INFORMATION,
        PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
        WinBuiltinAdministratorsSid, WinLocalSystemSid,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

/// Whether this user, an administrator or the system created what `handle`
/// leads to. The last two can do everything anyway, and what a program with
/// administrator rights creates belongs to the administrators.
pub(crate) fn is_trusted(handle: &impl AsRawHandle) -> io::Result<bool> {
    let user = own_user()?;
    let mut owner: PSID = null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the handle is open while it is borrowed, and both results are
    // places for one pointer. The others are optional.
    let result = unsafe {
        GetSecurityInfo(
            handle.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &raw mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &raw mut descriptor,
        )
    };
    if result != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(result.cast_signed()));
    }
    // SAFETY: the call succeeded, so `owner` is null or points into
    // `descriptor`, which is freed below. `user` starts with a `TOKEN_USER`,
    // whose pointer leads into the same buffer.
    let trusted = !owner.is_null()
        && unsafe {
            let own = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            EqualSid(owner, own) != 0
                || IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0
                || IsWellKnownSid(owner, WinLocalSystemSid) != 0
        };
    // SAFETY: `GetSecurityInfo` asks for exactly this, once.
    unsafe { LocalFree(descriptor) };
    Ok(trusted)
}

/// A `TOKEN_USER` and what it points to. The numbers keep it aligned.
fn own_user() -> io::Result<Vec<u64>> {
    let mut token = null_mut();
    // SAFETY: the process handle needs no closing, and `token` is a place for
    // one handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: it was just opened, and nothing else closes it.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    // Room for the structure and the longest possible identifier, 68 bytes.
    let mut buffer = vec![0_u64; 32];
    let mut used = 0;
    // SAFETY: the length is that of the buffer in bytes.
    let result = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            256,
            &raw mut used,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use super::*;

    #[test]
    fn only_what_the_user_or_the_system_made_is_trusted() {
        let own = tempfile::tempfile().unwrap();
        assert!(is_trusted(&own).unwrap());
        // Belongs to TrustedInstaller, which is neither.
        let foreign = File::open(r"C:\Windows\System32\kernel32.dll").unwrap();
        assert!(!is_trusted(&foreign).unwrap());
    }
}
