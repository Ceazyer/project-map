//! Windows-only secret storage and bounded, redirect-free HTTP.
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_NOT_FOUND},
    Networking::WinHttp::*,
    Security::Credentials::*,
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn store(url: &str, key: &str) -> Result<(), String> {
    if key.len() > 2048 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("密钥应为可打印 ASCII，长度不超过 2048".into());
    }
    let mut target = wide(&format!("ProjectMap/api/{url}"));
    unsafe {
        let ok = if key.is_empty() {
            CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) != 0
                || GetLastError() == ERROR_NOT_FOUND
        } else {
            let cred = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: target.as_mut_ptr(),
                CredentialBlob: key.as_ptr() as _,
                CredentialBlobSize: key.len() as _,
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };
            CredWriteW(&cred, 0) != 0
        };
        if ok {
            Ok(())
        } else {
            Err("无法更新 Windows 凭据".into())
        }
    }
}
pub fn secret(url: &str) -> Result<String, String> {
    let mut ptr = null_mut();
    unsafe {
        if CredReadW(
            wide(&format!("ProjectMap/api/{url}")).as_ptr(),
            CRED_TYPE_GENERIC,
            0,
            &mut ptr,
        ) == 0
        {
            return if GetLastError() == ERROR_NOT_FOUND {
                Ok(String::new())
            } else {
                Err("无法读取 Windows 凭据".into())
            };
        }
        let c = &*ptr;
        let bytes = if c.CredentialBlobSize == 0 {
            vec![]
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
        };
        CredFree(ptr.cast());
        if !bytes.iter().all(u8::is_ascii_graphic) {
            return Err("凭据格式无效".into());
        }
        String::from_utf8(bytes).map_err(|_| "凭据格式无效".into())
    }
}
pub struct Endpoint<'a> {
    host: &'a str,
    port: u16,
    secure: bool,
    path: &'a str,
}
pub fn parse(url: &str) -> Result<Endpoint<'_>, String> {
    let bad = "请输入完整 HTTPS 地址，本机回环地址可使用 HTTP";
    let (scheme, rest) = url.split_once("://").ok_or(bad)?;
    let secure = scheme == "https";
    let (authority, path) = rest.split_once('/').ok_or(bad)?;
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| bad)?),
        None => (authority, if secure { 443 } else { 80 }),
    };
    if url.len() > 512
        || host.is_empty()
        || port == 0
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        || !(secure || scheme == "http" && matches!(host, "127.0.0.1" | "localhost"))
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
        || path.contains("..")
        || url.to_ascii_lowercase().contains("sk-")
        || !url.ends_with("/chat/completions")
    {
        return Err(bad.into());
    }
    Ok(Endpoint {
        host,
        port,
        secure,
        path: &rest[authority.len()..],
    })
}
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn check(ok: i32) -> Result<(), String> {
    if ok != 0 {
        Ok(())
    } else {
        let code = unsafe { GetLastError() };
        if code == 12002 {
            return Err("模型请求超时（WinHTTP 12002）。请缩小代码片段，确认服务状态后再试。请求可能已计费。".into());
        }
        Err(format!("网络请求失败，WinHTTP {code}"))
    }
}
fn handle(p: *mut c_void) -> Result<Handle, String> {
    check((!p.is_null()) as i32)?;
    Ok(Handle(p))
}
pub fn request(url: &str, body: Option<&[u8]>) -> Result<serde_json::Value, String> {
    let ep = parse(url)?;
    let key = secret(url)?;
    let mut headers =
        String::from("Content-Type: application/json\r\nAccept: application/json\r\n");
    if !key.is_empty() {
        headers.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    let path = if body.is_none() {
        format!(
            "{}/models",
            ep.path
                .strip_suffix("/chat/completions")
                .ok_or("模型地址格式不正确")?
        )
    } else {
        ep.path.into()
    };
    let mut bytes = vec![];
    unsafe {
        let session = handle(WinHttpOpen(
            wide(concat!("ProjectMap/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            if matches!(ep.host, "localhost" | "127.0.0.1") {
                WINHTTP_ACCESS_TYPE_NO_PROXY
            } else {
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
            },
            null(),
            null(),
            0,
        ))?;
        check(WinHttpSetTimeouts(session.0, 5000, 8000, 15000, 105000))?;
        let conn = handle(WinHttpConnect(
            session.0,
            wide(ep.host).as_ptr(),
            ep.port,
            0,
        ))?;
        let req = handle(WinHttpOpenRequest(
            conn.0,
            wide(if body.is_none() { "GET" } else { "POST" }).as_ptr(),
            wide(&path).as_ptr(),
            null(),
            null(),
            null(),
            if ep.secure { WINHTTP_FLAG_SECURE } else { 0 },
        ))?;
        for (option, val) in [
            (
                WINHTTP_OPTION_DISABLE_FEATURE,
                WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES,
            ),
            (
                WINHTTP_OPTION_AUTOLOGON_POLICY,
                WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
            ),
        ] {
            check(WinHttpSetOption(
                req.0,
                option,
                (&val as *const u32).cast(),
                4,
            ))?;
        }
        let data = body.unwrap_or_default();
        let n = data.len() as u32;
        let started = std::time::Instant::now();
        check(WinHttpSendRequest(
            req.0,
            wide(&headers).as_ptr(),
            u32::MAX,
            if n == 0 { null() } else { data.as_ptr().cast() },
            n,
            n,
            0,
        ))?;
        check(WinHttpReceiveResponse(req.0, null_mut()))?;
        let mut status = 0u32;
        check(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut 4u32,
            null_mut(),
        ))?;
        if status != 200 {
            let reason = match status {
                401 | 403 => "请检查密钥和模型权限",
                429 => "请求限流或额度不足",
                300..=399 => "禁止重定向，请填写最终端点",
                _ => "请检查地址、模型名称和服务状态",
            };
            return Err(format!("HTTP {status} · {reason}"));
        }
        let mut buf = [0u8; 8192];
        loop {
            let remaining = 135_000u128.saturating_sub(started.elapsed().as_millis());
            if remaining == 0 {
                return Err("模型响应超时，请缩小请求范围".into());
            }
            let timeout = remaining.min(30_000) as u32;
            check(WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_RECEIVE_TIMEOUT,
                (&timeout as *const u32).cast(),
                4,
            ))?;
            let mut n = 0;
            check(WinHttpReadData(
                req.0,
                buf.as_mut_ptr().cast(),
                buf.len() as _,
                &mut n,
            ))?;
            if n == 0 {
                break;
            }
            if bytes.len() + n as usize > 2 * 1024 * 1024 {
                return Err("响应超过 2 MiB".into());
            }
            bytes.extend_from_slice(&buf[..n as usize]);
        }
    }
    let mut json: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "响应不是有效 JSON")?;
    fn redact(v: &mut serde_json::Value, key: &str) {
        use serde_json::Value::*;
        match v {
            String(s) => *s = s.replace(key, "[已隐藏]"),
            Array(a) => a.iter_mut().for_each(|v| redact(v, key)),
            Object(o) => o.values_mut().for_each(|v| redact(v, key)),
            _ => (),
        }
    }
    if !key.is_empty() {
        redact(&mut json, &key);
    }
    Ok(json)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_is_endpoint_bound_and_echo_is_redacted() {
        use std::io::{BufRead, BufReader, Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/test-{}/chat/completions",
            server.local_addr().unwrap(),
            std::process::id()
        );
        let other = url.replace("/test-", "/different-");
        assert!(secret(&url).unwrap().is_empty());
        assert!(store(&url, "x\r\nbad").is_err());
        let sample = "synthetic-credential";
        store(&url, sample).unwrap();
        let responder = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            // Consume all headers before closing so WinHTTP cannot see a reset.
            let auth = reader
                .lines()
                .map_while(Result::ok)
                .take_while(|s| !s.is_empty())
                .fold(false, |found, line| {
                    found || line.eq_ignore_ascii_case(&format!("Authorization: Bearer {sample}"))
                });
            let body = format!(r#"{{"data":[{{"id":"{sample}"}}]}}"#);
            let response = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
            // Keep the listener end alive until the client consumes the entire body.
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                .unwrap();
            let _ = stream.read(&mut [0u8; 1]);
            auth && first.contains("/models ")
        });
        let response = request(&url, None);
        store(&url, "").unwrap();
        assert!(secret(&url).unwrap().is_empty() && secret(&other).unwrap().is_empty());
        assert_eq!(response.unwrap()["data"][0]["id"], "[已隐藏]");
        assert!(responder.join().unwrap());
    }
}
