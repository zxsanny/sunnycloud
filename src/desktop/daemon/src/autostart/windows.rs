use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::TaskScheduler::{
    ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, HRESULT, Result as ComResult};

use super::task::task_xml;
use super::{Autostart, AutostartError, SystemAutostart};
use crate::ipc::current_user_sid;
use crate::windows_com::in_apartment;

impl Autostart for SystemAutostart {
    fn is_on(&self) -> Result<bool, AutostartError> {
        let name = task_name(&current_user_sid()?);
        in_apartment(|| {
            // SAFETY: a plain COM call in this thread's apartment; the argument outlives it.
            let task = unsafe { root_folder()?.GetTask(&BSTR::from(&name)) };
            match task {
                // SAFETY: as above.
                Ok(task) => Ok(unsafe { task.Enabled() }?.as_bool()),
                Err(error) if is_missing(&error) => Ok(false),
                Err(error) => Err(error),
            }
        })
        .map_err(refused)
    }

    fn set(&self, on: bool) -> Result<(), AutostartError> {
        let sid = current_user_sid()?;
        let name = task_name(&sid);
        if !on {
            // SAFETY: a plain COM call in this thread's apartment; the argument outlives it.
            let removed =
                in_apartment(|| unsafe { root_folder()?.DeleteTask(&BSTR::from(&name), 0) });
            return match removed {
                Err(error) if !is_missing(&error) => Err(refused(error)),
                Ok(()) | Err(_) => Ok(()),
            };
        }
        let xml = task_xml(&self.program, &sid)?;
        in_apartment(|| {
            let none = VARIANT::default();
            // SAFETY: a plain COM call in this thread's apartment; every argument outlives it.
            unsafe {
                root_folder()?.RegisterTask(
                    &BSTR::from(&name),
                    &BSTR::from(&xml),
                    TASK_CREATE_OR_UPDATE.0,
                    &none,
                    &none,
                    TASK_LOGON_INTERACTIVE_TOKEN,
                    &none,
                )
            }
            .map(drop)
        })
        .map_err(refused)
    }
}

/// All users of the computer share one folder of tasks.
fn task_name(sid: &str) -> String {
    format!("sunnycloud {sid}")
}

fn root_folder() -> ComResult<ITaskFolder> {
    let none = VARIANT::default();
    // SAFETY: plain COM calls in this thread's apartment; every argument outlives its call.
    unsafe {
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        service.Connect(&none, &none, &none, &none)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

fn is_missing(error: &windows::core::Error) -> bool {
    error.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0)
}

fn refused(error: windows::core::Error) -> AutostartError {
    AutostartError::Refused(error.to_string())
}
