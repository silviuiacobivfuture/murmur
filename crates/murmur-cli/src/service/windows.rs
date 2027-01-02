//! Windows: a Task Scheduler task that runs when this user logs in.

use std::path::PathBuf;

use super::{Action, Service, ServiceState, System, ask, must, write, xml_escape};
use crate::CliError;

/// Task Scheduler has no growing delay. One minute is its shortest interval and
/// 255 its highest count. Its defaults would stop the daemon on battery power
/// and after three days.
pub fn logon_task(program: &str, user: &str, at_logon: bool) -> String {
    let (program, user) = (xml_escape(program), xml_escape(user));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>murmur: messages, files and clipboard between your machines</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>{at_logon}</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure>
      <Interval>PT1M</Interval>
      <Count>255</Count>
    </RestartOnFailure>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{program}</Command>
      <Arguments>daemon</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Tasks share one namespace between all users of a computer.
fn task_name(service: &Service) -> String {
    let user = service.user.rsplit('\\').next().unwrap_or_default();
    format!("murmur-{user}")
}

fn register(service: &Service, at_logon: bool, system: &mut dyn System) -> Result<(), CliError> {
    let path: PathBuf = service.data.join("task.xml");
    let text = logon_task(service.program()?, &service.user, at_logon).replace('\n', "\r\n");
    // schtasks accepts only UTF-16 reliably.
    let bytes: Vec<u8> = std::iter::once(0xfeff)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    write(&path, &bytes)?;
    let (name, file) = (task_name(service), path.to_string_lossy());
    must(
        system,
        "schtasks",
        &["/Create", "/F", "/TN", &name, "/XML", &file],
    )
}

pub(super) fn apply(
    service: &Service,
    action: Action,
    system: &mut dyn System,
) -> Result<(), CliError> {
    let name = task_name(service);
    let before = state(service, system)?;
    let registered = before.detail != MISSING;
    if action == Action::Enable
        || (!registered && matches!(action, Action::Start | Action::Restart))
    {
        register(service, action == Action::Enable, system)?;
    }
    match action {
        Action::EnableLater => register(service, true, system),
        Action::Disable if registered => register(service, false, system),
        Action::Stop if before.running => must(system, "schtasks", &["/End", "/TN", &name]),
        Action::Remove if registered => {
            if before.running {
                must(system, "schtasks", &["/End", "/TN", &name])?;
            }
            must(system, "schtasks", &["/Delete", "/F", "/TN", &name])
        }
        Action::Disable | Action::Stop | Action::Remove => Ok(()),
        Action::Enable | Action::Start if before.running => Ok(()),
        Action::Enable | Action::Start => must(system, "schtasks", &["/Run", "/TN", &name]),
        Action::Restart => {
            if before.running {
                must(system, "schtasks", &["/End", "/TN", &name])?;
            }
            must(system, "schtasks", &["/Run", "/TN", &name])
        }
    }
}

const MISSING: &str = "not registered";

pub(super) fn state(service: &Service, system: &mut dyn System) -> Result<ServiceState, CliError> {
    let name = task_name(service);
    let ran = ask(system, "schtasks", &["/Query", "/TN", &name, "/XML"])?;
    if !ran.success {
        return Ok(ServiceState {
            enabled: false,
            running: false,
            outdated: false,
            edited: false,
            detail: MISSING.into(),
        });
    }
    // The table's headings and states are translated, but 267009 always means
    // that the task is running.
    let query = ["/Query", "/TN", &name, "/V", "/FO", "CSV", "/NH"];
    let running = ask(system, "schtasks", &query)?
        .stdout
        .contains("\"267009\"");
    let program = xml_escape(service.program()?);
    Ok(ServiceState {
        enabled: ran
            .stdout
            .split_once("<LogonTrigger>")
            .and_then(|(_, rest)| rest.split_once("</LogonTrigger>"))
            .is_some_and(|(trigger, _)| !trigger.contains("<Enabled>false</Enabled>")),
        running,
        // murmur registers it again only if it is missing.
        edited: false,
        outdated: !ran
            .stdout
            .contains(&format!("<Command>{program}</Command>")),
        detail: if running { "running" } else { "ready" }.into(),
    })
}
