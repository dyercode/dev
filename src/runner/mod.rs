use std::path::{Path, PathBuf};
use std::process::Command;

use crate::command::{Commands, UserCommand, read_yaml};
use crate::filesystem::cwd;
use crate::{command::SubCommand, err::DevError, filesystem::cd};

fn run_command(command: &str) -> Result<(), DevError> {
    match Command::new("sh").arg("-c").arg(command).status() {
        Ok(status) => match status.code() {
            Some(0) => Ok(()),
            Some(_) => Err(DevError::ProcessFailed),
            None => unreachable!("this is how you make no status code"),
        },
        Err(err) => unreachable!(
            "the method to make sh actually fail turns out to be: {:?}",
            err
        ),
    }
}

pub fn run_project_commands(sub_command: &SubCommand, commands: Commands) -> Result<(), DevError> {
    log::info!("run_project_command {:?}:{:?}", sub_command, commands);
    match commands.by_sub_command(sub_command) {
        UserCommand::None => Err(DevError::CommandUndefined(sub_command.clone())),
        UserCommand::Command(cmd) => run_command(&cmd),
        UserCommand::Commands(cmds) => cmds.iter().try_for_each(|cmd| run_command(cmd)),
    }
}

fn project_dir(path: &Path) -> Result<PathBuf, DevError> {
    path.canonicalize()
        .map_err(|_| DevError::DirectoryManipulationFailed)
}

pub fn process_command(command: &SubCommand) -> Result<(), DevError> {
    process_project(command, &project_dir(Path::new("."))?, &mut Vec::new())
}

fn process_project(
    command: &SubCommand,
    project: &Path,
    ancestors: &mut Vec<PathBuf>,
) -> Result<(), DevError> {
    log::info!("processing command");
    // todo - put this somewhere better
    let dev_path = Path::new("./dev.yml");
    read_yaml(dev_path).and_then(|root| {
        log::info!("config: {:?}", root);
        match (root.subprojects, root.commands) {
            (None, None) => Err(DevError::YmlProblem(format!(
                "{}, no tasks or subprojects present",
                cwd()
                    .ok()
                    .and_then(|path| path.to_str().map(str::to_owned))
                    .unwrap_or("no directory found".to_string())
            ))),
            (None, Some(commands)) => run_project_commands(command, commands),
            (Some(sp), Some(commands)) if sp.is_empty() => run_project_commands(command, commands),
            (Some(sp), _) => sp
                .iter()
                .try_for_each(|name| run_subproject(command, project, name, ancestors)),
        }
    })
}

pub fn run_subproject_command(
    command: &SubCommand,
    cwd: &Path,
    sub_project: &str,
) -> Result<(), DevError> {
    run_subproject(command, &project_dir(cwd)?, sub_project, &mut Vec::new())
}

fn run_subproject(
    command: &SubCommand,
    cwd: &Path,
    sub_project: &str,
    ancestors: &mut Vec<PathBuf>,
) -> Result<(), DevError> {
    log::info!("run_subproject_command {:?}:{}", command, sub_project);
    let root = ancestors.first().map_or(cwd, PathBuf::as_path);
    let resolve = |path: PathBuf| {
        let path = path
            .canonicalize()
            .map_err(|_| DevError::SubProjectNotFound(sub_project.to_owned()))?;
        if !path.starts_with(root) {
            return Err(DevError::SubProjectOutsideRoot(sub_project.to_owned()));
        }
        Ok(path)
    };

    let sub_path = resolve(cwd.join(sub_project))?;
    if sub_path == cwd || ancestors.contains(&sub_path) {
        return Err(DevError::SubProjectCycle(sub_project.to_owned()));
    }
    resolve(sub_path.join("dev.yml"))?;

    // Only active ancestors are cycles. Siblings may share a subproject.
    cd(&sub_path)?;
    ancestors.push(cwd.to_path_buf());
    let result = process_project(command, &sub_path, ancestors);
    ancestors.pop();
    cd(cwd)?;
    result.map_err(|err| match err {
        DevError::SubProjectCycle(_) | DevError::SubProjectOutsideRoot(_) => err,
        _ => DevError::SubProjectFailed(sub_project.to_owned()),
    })
}
