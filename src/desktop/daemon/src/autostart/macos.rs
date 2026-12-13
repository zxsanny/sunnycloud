//! The start at sign-in as a launch agent of the application bundle, registered with `SMAppService`. The agent's
//! property list (`macos/` of this crate) is part of the bundle, so outside a signed bundle the system refuses.

use objc2_foundation::NSString;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use super::{Autostart, AutostartError, SystemAutostart};

/// In `Contents/Library/LaunchAgents` of the bundle.
const AGENT_PLIST: &str = "com.zxsanny.drive.daemon.plist";

impl Autostart for SystemAutostart {
    fn is_on(&self) -> Result<bool, AutostartError> {
        let agent = NSString::from_str(AGENT_PLIST);
        // SAFETY: a plain message with a string that lives for the call; the answers are owned.
        let status = unsafe { SMAppService::agentServiceWithPlistName(&agent).status() };
        Ok(status == SMAppServiceStatus::Enabled)
    }

    fn set(&self, on: bool) -> Result<(), AutostartError> {
        let agent = NSString::from_str(AGENT_PLIST);
        // SAFETY: as above; the error is owned too.
        let answer = unsafe {
            let service = SMAppService::agentServiceWithPlistName(&agent);
            if on {
                service.registerAndReturnError()
            } else if service.status() == SMAppServiceStatus::NotRegistered {
                Ok(())
            } else {
                service.unregisterAndReturnError()
            }
        };
        answer.map_err(|error| AutostartError::Refused(error.localizedDescription().to_string()))
    }
}
