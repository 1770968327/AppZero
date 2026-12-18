//! One local duplex channel per user-initiated session. Only the expected
//! foreground process and SCM service PID are accepted. No arbitrary commands.
use super::*;
use std::{
    io::{Read, Write},
    os::windows::io::{AsRawHandle, FromRawHandle},
};
use windows_sys::Win32::{
    Security::{Authorization::*, SECURITY_ATTRIBUTES},
    Storage::FileSystem::*,
    System::Pipes::*,
};

fn name(token: &str) -> Result<PathBuf> {
    ensure!(token.len() == 32 && token.bytes().all(|c| c.is_ascii_hexdigit()), "跟踪会话标识不正确");
    Ok(PathBuf::from(format!(r"\\.\pipe\AppZero.Trace.{token}")))
}
pub struct Pipe(fs::File);
impl Pipe {
    pub fn listen(token: &str) -> Result<Self> {
        let path = name(token)?;
        let mut descriptor = null_mut();
        let sddl = wide("D:P(A;;GA;;;OW)(A;;GA;;;SY)(A;;GA;;;LS)");
        unsafe {
            ok(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            ))?;
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            let h = CreateNamedPipeW(
                wide(&path.to_string_lossy()).as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_REJECT_REMOTE_CLIENTS | PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_NOWAIT,
                1,
                65536,
                1048576,
                1000,
                &sa,
            );
            let error = io::Error::last_os_error();
            LocalFree(descriptor);
            if h == INVALID_HANDLE_VALUE {
                return Err(error.into());
            }
            Ok(Self(fs::File::from_raw_handle(h)))
        }
    }
    pub fn accept(&self) -> Result<Option<u32>> {
        let h = self.0.as_raw_handle();
        unsafe {
            if ConnectNamedPipe(h, null_mut()) == 0 {
                match GetLastError() {
                    ERROR_PIPE_CONNECTED => (),
                    ERROR_PIPE_LISTENING => return Ok(None),
                    e => return Err(io::Error::from_raw_os_error(e as i32).into()),
                }
            }
            let mut pid = 0;
            ok(GetNamedPipeClientProcessId(h, &mut pid))?;
            Ok(Some(pid))
        }
    }
    pub fn connect(token: &str, expected: u32) -> Result<Self> {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
            .open(name(token)?)?;
        let h = file.as_raw_handle();
        unsafe {
            let mut pid = 0;
            ok(GetNamedPipeServerProcessId(h, &mut pid))?;
            ensure!(pid == expected && pid > 0, "前台进程身份不匹配");
            ok(SetNamedPipeHandleState(h, &(PIPE_READMODE_MESSAGE | PIPE_NOWAIT), null(), null()))?;
        }
        Ok(Self(file))
    }
    pub fn send(&mut self, s: &Signal) -> Result<()> {
        let bytes = serde_json::to_vec(s)?;
        ensure!(bytes.len() <= 65536 && self.0.write(&bytes)? == bytes.len(), "跟踪通道暂时不可写");
        Ok(())
    }
    pub fn receive(&mut self) -> Result<Option<Signal>> {
        let mut len = 0;
        unsafe { ok(PeekNamedPipe(self.0.as_raw_handle(), null_mut(), 0, null_mut(), null_mut(), &mut len))? }
        if len == 0 {
            return Ok(None);
        }
        ensure!(len <= 65536, "事件超出大小限制");
        let mut next = vec![0; len as usize];
        self.0.read_exact(&mut next)?;
        Ok(Some(serde_json::from_slice(&next)?))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_packets_never_need_a_system_service() -> Result<()> {
        let token = uuid::Uuid::new_v4().simple().to_string();
        let mut a = Pipe::listen(&token)?;
        assert!(a.accept()?.is_none());
        let mut b = Pipe::connect(&token, std::process::id())?;
        assert_eq!(a.accept()?, Some(std::process::id()));
        b.send(&Signal::Ready)?;
        b.send(&Signal::Heartbeat)?;
        assert!(matches!(a.receive()?, Some(Signal::Ready)));
        assert!(matches!(a.receive()?, Some(Signal::Heartbeat)));
        a.send(&Signal::Pause(true))?;
        assert!(matches!(b.receive()?, Some(Signal::Pause(true))));
        drop(a);
        assert!(b.receive().is_err());
        assert!(Pipe::listen("invalid").is_err());
        Ok(())
    }
}
