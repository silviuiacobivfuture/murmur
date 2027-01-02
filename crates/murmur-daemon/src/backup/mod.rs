//! An encrypted copy of everything that murmur knows on a machine, and the way back. Only
//! for the Human: no agent can make one, look into one, or bring one back.
//!
//! `write` makes the file out of `records`, and `keeps` says what goes in. `auto` makes one
//! each day, `shelf` says which ones stay, and `copies` takes them to other machines.
//! `restore` brings one back: `stage` builds it beside what is there, and it counts from
//! the next time that murmur opens its data. `lost` is for a machine that is gone.

mod apart;
mod auto;
mod copies;
mod keeps;
mod lost;
mod records;
mod restore;
mod shelf;
mod stage;
mod write;

use std::{path::PathBuf, sync::Mutex};

use murmur_proto::{BackupAsk, BackupReply, LogLevel, Reply, Secret};
use tokio::{
    sync::{Mutex as AsyncMutex, Notify},
    task::block_in_place,
};

use self::write::{Key, machine, write};
pub(crate) use self::{auto::run, copies::keep, stage::settle};
use crate::{
    BackupError, DaemonError, LoginError, clients::By, house::House, hub::now, own::password,
    profile::random, requests::After,
};

/// In `own::Own`.
#[derive(Default)]
pub(crate) struct State {
    /// Held while a backup is made or brought back.
    alone: AsyncMutex<()>,
    /// Held while a piece of another machine's backup is written.
    taking: Mutex<()>,
    book: Mutex<Option<auto::Book>>,
    apart: Mutex<apart::Seen>,
    /// Something about the automatic ones changed.
    poke: Notify,
}

/// Makes the key. Slow by design.
fn key(secret: &Secret) -> Result<Key, DaemonError> {
    let seed = random()?;
    let key = murmur_pair::backup_key(&secret.0, &seed)?;
    Ok(Key { seed, key })
}

pub(crate) async fn handle(
    house: &House,
    ask: BackupAsk,
    by: &By,
) -> Result<(Reply, After), DaemonError> {
    // `login` lets everybody pass on a machine without a room, and some of this needs no
    // password.
    if by.is_agent {
        return Err(LoginError::Agent.into());
    }
    let compared = &by.compared;
    let mut after = After::Nothing;
    let reply = match ask {
        BackupAsk::Show => BackupReply::State(auto::state(house)?),
        BackupAsk::LookLost { machine } => BackupReply::Lost(lost::look(house, machine).await?),
        BackupAsk::Lost { machine, password } => {
            lost::remove(house, machine, password, compared).await?
        }
        BackupAsk::Make {
            file,
            secret,
            files,
            password: typed,
        } => {
            murmur_pair::check_backup_password(&secret.0)?;
            let _alone = alone(house)?;
            compared.note(&password::typed(house, typed).await?);
            let made = block_in_place(|| {
                let path = place(house, file)?;
                write(house, &path, &key(&secret)?, files)
            });
            let made = match made {
                Ok(made) => made,
                Err(error) => {
                    house.first().hub.problem(&error);
                    return Err(error);
                }
            };
            auto::log(
                house,
                LogLevel::Info,
                format!("The Human made a backup of {} bytes", made.bytes),
            );
            BackupReply::Made(made)
        }
        BackupAsk::Auto {
            settings,
            secret,
            password: typed,
        } => {
            compared.note(&password::typed(house, typed).await?);
            let key = match secret {
                Some(secret) => {
                    murmur_pair::check_backup_password(&secret.0)?;
                    let key = block_in_place(|| key(&secret))?;
                    Some((key.seed, *key.key))
                }
                None => None,
            };
            if settings.on && key.is_none() && auto::load(house)?.key.is_none() {
                return Err(BackupError::NoPassword.into());
            }
            if let Some(folder) = &settings.folder
                && !(folder.is_absolute() && folder.is_dir())
            {
                return Err(BackupError::Folder(folder.clone()).into());
            }
            auto::set(house, settings, key)?;
            BackupReply::State(auto::state(house)?)
        }
        BackupAsk::Look { file, secret } => {
            let house = house.shared()?;
            BackupReply::Preview(restore::look(&house, &file, &secret).await?)
        }
        BackupAsk::Restore {
            file,
            secret,
            machine,
            how,
            password,
        } => {
            let _alone = alone(house)?;
            let house = house.shared()?;
            let wanted = restore::Wanted {
                file: &file,
                secret: &secret,
                machine,
                how,
                password,
            };
            let restored = restore::run(&house, wanted, compared).await;
            let restored = restored.inspect_err(|error| house.first().hub.problem(error))?;
            after = After::Reopen;
            BackupReply::Restored(restored)
        }
    };
    Ok((Reply::Backup(reply), after))
}

fn alone(house: &House) -> Result<tokio::sync::MutexGuard<'_, ()>, DaemonError> {
    let alone = house.own.backup.alone.try_lock();
    alone.map_err(|_| BackupError::Running.into())
}

/// Where a backup goes that the Human makes now.
fn place(house: &House, typed: Option<PathBuf>) -> Result<PathBuf, DaemonError> {
    let name = machine(house).ok_or(BackupError::NothingThere)?;
    let name = shelf::name("murmur-", &name, now());
    Ok(match typed {
        Some(path) if path.is_dir() => path.join(name),
        Some(path) => path,
        None => {
            let folder = auto::load(house)?.folder(house);
            shelf::ready(house, &folder)?;
            folder.join(name)
        }
    })
}
