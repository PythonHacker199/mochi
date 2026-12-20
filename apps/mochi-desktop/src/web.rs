//! One small question to a web service, over a checked connection.

use windows::Win32::Foundation::{E_FAIL, ERROR_INVALID_DATA};
use windows::Win32::Networking::WinHttp::*;
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

/// Answers are small; anything longer is a mistake.
const MOST: usize = 1024 * 1024;

/// Closes a handle when it is no longer needed.
struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(handle: *mut core::ffi::c_void) -> Result<Self> {
        if handle.is_null() { Err(Error::from_thread()) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Gets the text at `https://host/path`. `path` must already be escaped.
pub fn get(agent: &str, host: &str, path: &str) -> Result<String> {
    let none = PCWSTR::null();
    let mut bytes = Vec::new();
    // SAFETY: handles are checked and closed in reverse order; strings and buffers
    // outlive the calls that use them.
    unsafe {
        let agent = HSTRING::from(agent);
        let session = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, none, none, 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 10_000)?;
        let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let path = HSTRING::from(path);
        let kinds = std::ptr::null();
        let ask = WinHttpOpenRequest(server.0, w!("GET"), &path, none, none, kinds, WINHTTP_FLAG_SECURE);
        let ask = Handle::new(ask)?;
        // Windows checks the certificate; this also asks whether it was taken back.
        let revoked = WINHTTP_ENABLE_SSL_REVOCATION.to_ne_bytes();
        WinHttpSetOption(Some(ask.0), WINHTTP_OPTION_ENABLE_FEATURE, Some(&revoked))?;
        WinHttpSendRequest(ask.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut())?;

        let (mut status, mut size) = (0u32, 4u32);
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        let out = Some((&raw mut status).cast());
        WinHttpQueryHeaders(ask.0, what, none, out, &mut size, std::ptr::null_mut())?;
        if status != 200 {
            return Err(Error::new(E_FAIL, format!("the service answered with {status}")));
        }
        let mut part = [0u8; 8192];
        loop {
            let mut read = 0;
            WinHttpReadData(ask.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read)?;
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&part[..read as usize]);
            if bytes.len() > MOST {
                return Err(ERROR_INVALID_DATA.into());
            }
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
